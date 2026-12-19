//! Selection: connect, list the inputs, close. No stream is created.

use super::blocks::{self, NodeInfo};
use hindsight_audio::SourceError;
use pipewire::{context::ContextRc, keys, main_loop::MainLoopRc, types::ObjectType};
use std::{cell::RefCell, fmt::Display, rc::Rc, time::Duration};

/// How long the server gets to list its objects.
const LIMIT: Duration = Duration::from_secs(2);

/// Succeeds when a server answers and has at least one input.
pub(super) fn probe() -> Result<(), SourceError> {
    blocks::require_input(&list_nodes()?)
}

/// Connects, reads the registry once and closes the connection again.
fn list_nodes() -> Result<Vec<NodeInfo>, SourceError> {
    pipewire::init();
    let main_loop = MainLoopRc::new(None).map_err(other)?;
    let context = ContextRc::new(&main_loop, None).map_err(other)?;
    // The connection follows PIPEWIRE_REMOTE and XDG_RUNTIME_DIR; a refusal means no server.
    let core = context
        .connect_rc(None)
        .map_err(|_| SourceError::unavailable(blocks::NOT_RUNNING))?;
    let registry = core.get_registry_rc().map_err(other)?;

    let nodes = Rc::new(RefCell::new(Vec::new()));
    let _registry_listener = registry
        .add_listener_local()
        .global({
            let nodes = nodes.clone();
            move |global| {
                if global.type_ != ObjectType::Node {
                    return;
                }
                let Some(props) = global.props else { return };
                nodes.borrow_mut().push(NodeInfo {
                    id: global.id,
                    media_class: props.get(*keys::MEDIA_CLASS).unwrap_or_default().to_owned(),
                    name: props.get(*keys::NODE_NAME).unwrap_or_default().to_owned(),
                });
            }
        })
        .register();

    // The server answers the sync after it has sent every global, so the list is complete then.
    let pending = core.sync(0).map_err(other)?;
    let _core_listener = core
        .add_listener_local()
        .done({
            let main_loop = main_loop.clone();
            move |id, seq| {
                if id == pipewire::core::PW_ID_CORE && seq == pending {
                    main_loop.quit();
                }
            }
        })
        .register();

    // A server that connects but stays silent ends up with what it listed so far, which is
    // no input (or not enough of them) rather than a hang.
    let timer = main_loop.loop_().add_timer({
        let main_loop = main_loop.clone();
        move |_| main_loop.quit()
    });
    timer
        .update_timer(Some(LIMIT), None)
        .into_result()
        .map_err(other)?;

    main_loop.run();

    Ok(nodes.take())
}

/// A failure to set up the connection other than a refusal.
fn other(e: impl Display) -> SourceError {
    SourceError::unavailable(e.to_string())
}
