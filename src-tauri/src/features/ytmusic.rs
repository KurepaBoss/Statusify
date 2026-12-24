//! Settings → YouTube Music: runs the clients (crate::ytmusic) and publishes
//! extras.ytmusic {status: off | searching | locked | waiting | denied | connected,
//! app: "" | pear | ytmdesktop, code: what ytmdesktop shows while it asks}.

use super::{Ctx, Feature};
use std::sync::Arc;

pub struct YtMusic;

impl Feature for YtMusic {
    fn name(&self) -> &'static str {
        "ytmusic"
    }

    fn start(&self, ctx: &Arc<Ctx>) {
        use crate::ytmusic::{run, ytmd, Board, BASE};
        let board = Board::new(ctx.engine.clone());
        tokio::spawn(run(ctx.engine.clone(), ctx.outbox.clone(), BASE.into(), board.clone()));
        tokio::spawn(ytmd::run(ctx.engine.clone(), ctx.outbox.clone(), ytmd::BASE.into(), board));
    }
}
