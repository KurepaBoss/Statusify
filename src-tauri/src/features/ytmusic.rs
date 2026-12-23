//! Settings → YouTube Music: runs the client (crate::ytmusic) and publishes
//! extras.ytmusic {status: off | searching | waiting | denied | connected}.

use super::{Ctx, Feature};
use std::sync::Arc;

pub struct YtMusic;

impl Feature for YtMusic {
    fn name(&self) -> &'static str {
        "ytmusic"
    }

    fn start(&self, ctx: &Arc<Ctx>) {
        tokio::spawn(crate::ytmusic::run(ctx.engine.clone(), ctx.outbox.clone(), crate::ytmusic::BASE.into()));
    }
}
