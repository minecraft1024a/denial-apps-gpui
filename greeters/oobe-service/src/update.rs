//! The package update, asked of `org.denialwm.Packages1`: refresh the
//! repositories' databases, plan an upgrade, and apply it. The plan's
//! packages are the total the wizard's progress bar counts; Packages'
//! own `Progress` signal supplies the done count.
//!
//! Packages' Apply is authorized by polkit: the caller is this service,
//! root, so there is no agent to ask and no dialog before the first user
//! exists. The service being absent is not a failure of the wizard: the
//! update step says it is unavailable and goes on.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use denial_greeter_oobe_protocol::said;
use denial_packages::Packages1Proxy;
use futures_lite::StreamExt;
use zbus::Connection;

use crate::bus::{emit_progress, missing};

/// What `update` needs from the two signal streams.
enum Next {
    Progress(Option<(u32, u32)>),
    Finished(Option<(bool, String)>),
}

/// Runs the update to its end, emitting progress and a terminal status on
/// `Progress`, and clears `busy` whichever way it ends.
pub async fn run(connection: Connection, busy: Arc<AtomicBool>) {
    let status = update(&connection).await;
    emit_progress(&connection, &status).await;
    busy.store(false, Ordering::SeqCst);
}

/// Returns the terminal status (`up-to-date`, `finished`, `unavailable` or
/// `failed ...`), emitting `progress <done> <total>` as packages finish.
async fn update(connection: &Connection) -> String {
    let packages = match Packages1Proxy::new(connection).await {
        Ok(packages) => packages,
        Err(error) => return failure(&error),
    };
    if let Err(error) = packages.refresh().await {
        return failure(&error);
    }
    let plan = match packages.plan("upgrade", &[]).await {
        Ok(plan) => plan,
        Err(error) => return failure(&error),
    };
    if plan.changes.is_empty() {
        return said::UP_TO_DATE.to_owned();
    }
    let total = plan.changes.len() as u32;
    // Subscribe before applying, so no report is missed.
    let mut progress = match packages.receive_progress().await {
        Ok(stream) => stream,
        Err(error) => return failure(&error),
    };
    let mut finished = match packages.receive_finished().await {
        Ok(stream) => stream,
        Err(error) => return failure(&error),
    };
    if let Err(error) = packages.apply("upgrade", &[], &plan).await {
        return failure(&error);
    }
    emit_progress(connection, &said::progress(0, total)).await;
    loop {
        let next = futures_lite::future::race(
            async {
                match progress.next().await {
                    Some(signal) => match signal.args() {
                        Ok(args) => Next::Progress(Some((args.current, args.total))),
                        Err(_) => Next::Progress(None),
                    },
                    None => Next::Progress(None),
                }
            },
            async {
                match finished.next().await {
                    Some(signal) => match signal.args() {
                        Ok(args) => Next::Finished(Some((args.ok, args.text.to_string()))),
                        Err(_) => Next::Finished(Some((false, String::new()))),
                    },
                    None => Next::Finished(None),
                }
            },
        )
        .await;
        match next {
            Next::Progress(Some((done, total))) if total > 0 => {
                emit_progress(connection, &said::progress(done, total)).await;
            }
            Next::Progress(Some(_)) => {}
            Next::Progress(None) | Next::Finished(None) => {
                return said::failed("the package service stopped before it finished");
            }
            Next::Finished(Some((true, _))) => return said::FINISHED.to_owned(),
            Next::Finished(Some((false, why))) if why.is_empty() => {
                return said::failed("the update failed");
            }
            Next::Finished(Some((false, why))) => return said::failed(why),
        }
    }
}

/// A failure from Packages, or the service not being installed.
fn failure(error: &zbus::Error) -> String {
    if missing(error) {
        said::UNAVAILABLE.to_owned()
    } else {
        said::failed(error)
    }
}
