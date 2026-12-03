use crate::error::E;
use crossbeam_channel::{Receiver, Sender, unbounded};
use lazy_static::lazy_static;

use crate::translate::{TranslationRequest, Translator};

#[derive(Clone)]
pub struct TranslationQueue {
    sender: Sender<TranslationRequest>,
    receiver: Option<Receiver<TranslationRequest>>,
}

lazy_static! {
    pub static ref QUEUE: TranslationQueue = TranslationQueue::new().unwrap();
}

impl TranslationQueue {
    pub fn new() -> E<Self> {
        let (sender, receiver) = unbounded();
        Ok(Self {
            sender,
            receiver: Some(receiver),
        })
    }

    pub fn enqueue(&self, request: TranslationRequest) -> E<()> {
        log::debug!(
            "Enqueuing request for session with id {}",
            request.session_id
        );
        self.sender.send(request)?;
        log::debug!("Done");
        Ok(())
    }

    pub async fn queue_process(&self, rx: Receiver<TranslationRequest>) -> E<()> {
        for translation_request in rx.iter() {
            self.sender.send(translation_request)?;
        }
        Ok(())
    }

    pub fn subscribe<T: Translator>(&mut self, translator: &T) -> E<()> {
        while let Some(receiver) = &self.receiver {
            let req = receiver.recv()?;
            let session_id = req.session_id;
            log::debug!("Queue length: {}", receiver.len());
            if let Some(session) = crate::session::get_session_sync(&session_id) {
                if session.valid {
                    log::debug!(
                        "Sending job from session {} to translate, sequence_number is {}.",
                        session_id,
                        session.sequence_number
                    );
                    translator.translate(req)?;
                } else {
                    log::debug!("Skipping no longer valid session {}", session_id);
                }
            }
            log::warn!("Couldn't load session with id {}", &session_id);
        }
        log::debug!("Receiver closed.");
        Ok(())
    }
}

pub fn get_queue() -> TranslationQueue {
    (*QUEUE).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(session_id: usize, sequence_number: usize) -> TranslationRequest {
        TranslationRequest {
            session_id,
            sequence_number,
            payload: vec![0.0; 10],
            lang: "en".to_string(),
            sample_rate: 16000,
        }
    }

    #[test]
    fn enqueue_delivers_request_to_receiver() {
        let queue = TranslationQueue::new().unwrap();
        let req = request(1, 3);
        queue.enqueue(req.clone()).unwrap();

        let rx = queue.receiver.as_ref().expect("receiver should be present");
        let received = rx.recv().unwrap();
        assert_eq!(received.session_id, req.session_id);
        assert_eq!(received.sequence_number, req.sequence_number);
        assert_eq!(received.payload, req.payload);
        assert_eq!(received.lang, req.lang);
        assert_eq!(received.sample_rate, req.sample_rate);
    }

    #[test]
    fn enqueue_multiple_preserves_order() {
        let queue = TranslationQueue::new().unwrap();
        queue.enqueue(request(1, 0)).unwrap();
        queue.enqueue(request(1, 1)).unwrap();
        queue.enqueue(request(2, 0)).unwrap();

        let rx = queue.receiver.as_ref().expect("receiver should be present");
        assert_eq!(rx.recv().unwrap().sequence_number, 0);
        assert_eq!(rx.recv().unwrap().sequence_number, 1);
        assert_eq!(rx.recv().unwrap().session_id, 2);
    }
}
