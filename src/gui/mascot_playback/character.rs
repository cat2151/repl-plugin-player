//! Change the mascot's look to the singer the voice pane chose, off the UI thread.
use std::net::SocketAddr;
use std::sync::mpsc;

/// Shown for a singer the server has no PSD for.
const FALLBACK: &str = "ずんだもん";

struct Change {
    from: String,
    to: String,
}

pub(super) struct Worker {
    send: mpsc::Sender<Change>,
}

impl Worker {
    pub(super) fn start(address: SocketAddr) -> Self {
        let (send, receive) = mpsc::channel::<Change>();
        std::thread::spawn(move || {
            while let Ok(first) = receive.recv() {
                // Only the latest choice is shown; the look before the first one is
                // what the server already shows.
                let to = receive.try_iter().last().map_or(first.to, |last| last.to);
                if let Err(error) = apply(address, &first.from, &to) {
                    eprintln!("mascot-render-server change-character: {error}");
                }
            }
        });
        Self { send }
    }

    pub(super) fn change(&self, from: &str, to: &str) {
        let _ = self.send.send(Change {
            from: from.to_owned(),
            to: to.to_owned(),
        });
    }
}

fn apply(address: SocketAddr, from: &str, to: &str) -> Result<(), String> {
    let message = |error| format!("{error:#}");
    let names =
        mascot_render_client::mascot_render_server_psd_file_names_at(address).map_err(message)?;
    let look = look(&names, to);
    // Two singers without a PSD both show the fallback; asking again would pick
    // another of its skins at random.
    if self::look(&names, from) == look {
        return Ok(());
    }
    mascot_render_client::change_character_mascot_render_server_at(address, look).map_err(message)
}

fn look<'a>(psd_file_names: &[String], singer: &'a str) -> &'a str {
    if super::looks::has_look(psd_file_names, singer) {
        singer
    } else {
        FALLBACK
    }
}

#[cfg(test)]
mod tests;
