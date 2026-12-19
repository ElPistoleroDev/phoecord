//! Every desktop locator on one x86-64 image, as `phoecord sigs` prints them: the structural
//! locators' own checks, then the in-process transport's targets ([`crate::targets::Targets`]).

use crate::{
    Found,
    image::Image,
    index::Index,
    locate::{self, Family, LOCATORS},
    targets::Targets,
    x86,
};

/// One locator's name and what it found, or why it missed.
pub type Line = (String, Found<String>);

/// Runs every desktop locator on `ix`, an x86-64 image, and the transport targets.
#[allow(clippy::too_many_lines)]
pub fn desktop(image: &Image<'_>, ix: &Index<'_>) -> (Vec<Line>, Targets) {
    let mut lines: Vec<Line> = Vec::new();
    let mut report = |name: &str, found: Found<String>| lines.push((name.to_owned(), found));
    let at = |addr: usize| format!("{addr:#x}");
    let macho = false;
    let registry = ix.registry();
    let gateway_send = locate::gateway::send(ix);
    let ok_hint = gateway_send.as_ref().ok().map(|gw| gw.ok_tag);
    report(
        "gateway registry",
        registry
            .as_ref()
            .map(|registry| format!("{} events", registry.iter().count()))
            .map_err(Clone::clone),
    );
    report(
        "handler ok word",
        registry
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|registry| registry.ok_word_or(image, ix.isa, ok_hint))
            .map(|word| format!("{word:#x}")),
    );
    let abi = x86::Abi::of(image);
    if abi == x86::Abi::Win64 {
        report(
            "Windows restart",
            locate::windows_restart_script(image).map(at),
        );
    }
    let http = locate::http::http_transport(ix);
    report(
        "http transport",
        http.as_ref().map_err(Clone::clone).and_then(|http| {
            locate::entry_moved(image, http.send_fn)
                .map(|_| format!("{} request {:x?}", at(http.send_fn), http.request))
        }),
    );
    report(
        "http responses",
        http.as_ref().map_err(Clone::clone).and_then(|http| {
            http.response
                .clone()
                .map(|layout| format!("{} {layout:x?}", at(http.poll_fn)))
                .map_err(|err| format!("{} {err}", at(http.poll_fn)))
        }),
    );
    report(
        "gateway send",
        gateway_send.as_ref().map_err(Clone::clone).map(|gw| {
            format!(
                "{} ({} slots, ok {:#x})",
                at(gw.start_send_fn),
                gw.start_send_slots.len(),
                gw.ok_tag
            )
        }),
    );
    report(
        "gateway receive",
        locate::gateway::recv(ix).map(|recv| {
            recv.streams
                .iter()
                .map(|stream| format!("{} ({} slots)", at(stream.poll_next), stream.slots.len()))
                .collect::<Vec<_>>()
                .join(", ")
        }),
    );
    report(
        "dispatch observers",
        locate::gateway::dispatch_observers(ix)
            .map(|obs| format!("register {}, lock {:#x}", at(obs.register), obs.lock)),
    );
    report(
        "host allocator",
        match http
            .as_ref()
            .ok()
            .map(|http| (http.host_alloc, http.host_dealloc))
        {
            Some((Some(alloc), Some(dealloc))) => {
                Ok(format!("alloc {}, dealloc {}", at(alloc), at(dealloc)))
            }
            Some((alloc, dealloc)) => Err(format!(
                "alloc {}, dealloc {}",
                alloc.map_or_else(|| "missing".to_owned(), at),
                dealloc.map_or_else(|| "missing".to_owned(), at)
            )),
            None => Err("no http transport".to_owned()),
        },
    );
    report(
        "access enforced",
        locate::access_enforced(ix)
            .map(|func| at(func.start))
            .or_else(|e| {
                locate::access_enforced_inlined(ix)
                    .map(|sites| format!("{} inlined copies", sites.len()))
                    .map_err(|_| e)
            }),
    );
    if abi == x86::Abi::SysV && !macho {
        report(
            "va scaler lookup",
            locate::video::va_scaler(ix).map(|skip| at(skip.site)),
        );
    }
    let gpui = locate::gpui::gpui(ix);
    let layouts = gpui
        .as_ref()
        .map_err(|_| "needs the builders".to_owned())
        .and_then(|gpui| locate::gpui_layout::gpui_layouts(ix, gpui));
    report(
        "gpui layouts",
        layouts
            .as_ref()
            .map(|l| format!("{:x?} {:x?} {:x?}", l.div, l.switch, l.button))
            .map_err(Clone::clone),
    );
    report(
        "style offsets",
        layouts
            .as_ref()
            .map(|l| format!("{:x?}", l.style))
            .map_err(|_| "needs the layouts".to_owned()),
    );
    report(
        "hover style",
        gpui.as_ref()
            .ok()
            .zip(layouts.as_ref().ok())
            .ok_or_else(|| "needs the GPUI builders and layouts".to_owned())
            .and_then(|(gpui, layout)| locate::gpui::hover_style(ix, gpui, layout))
            .map(|hover| {
                let init = hover.default.map_or_else(|| "inlined".to_owned(), at);
                format!("slot +{:#x}, initializer {init}", hover.slot)
            }),
    );
    report(
        "img builders",
        layouts
            .as_ref()
            .map_err(|_| "needs the layouts".to_owned())
            .and_then(|l| locate::image::img_builders(ix, l.div.interactivity_size))
            .map(|img| format!("{img:x?}")),
    );
    report(
        "icon names",
        locate::menu::icon_names(image).map(|names| format!("{} names", names.len())),
    );
    report(
        "native modal",
        gpui.as_ref()
            .map_err(|_| "needs the builders".to_owned())
            .and_then(|gpui| {
                let layouts = layouts
                    .as_ref()
                    .map_err(|_| "needs the layouts".to_owned())?;
                locate::modal::modal(ix, gpui.div_into_any, &layouts.div)
            })
            .map(|found| modal_line(&found)),
    );
    let header = locate::header::message_header(ix);
    report(
        "header text",
        header
            .as_ref()
            .map_err(|_| "needs the message header".to_owned())
            .and_then(|header| locate::header::node_text(ix, header))
            .map(|text| {
                format!(
                    "node_new {}, text_color {}, push_text {}",
                    at(text.new),
                    at(text.color),
                    at(text.push)
                )
            }),
    );
    report(
        "header name style",
        header
            .as_ref()
            .map_err(|_| "needs the message header".to_owned())
            .and_then(|header| locate::header::name_style(ix, header))
            .map(|style| {
                format!(
                    "typography {} style {:#x}, scale {}, line_height {} {}px",
                    at(style.typography),
                    style.style,
                    at(style.scale),
                    at(style.line_height),
                    style.height
                )
            }),
    );

    for locator in LOCATORS
        .iter()
        .filter(|locator| locator.families.contains(&Family::Desktop))
    {
        report(locator.name, (locator.run)(ix));
    }
    let targets = Targets::locate(ix);
    for (name, found) in targets.report() {
        report(name, found);
    }
    (lines, targets)
}

fn modal_line(found: &locate::modal::Modal) -> String {
    format!(
        "overlay {:#x} ({} args), push {:#x}, new {:#x}, into_any {:#x}, child {:#x}, footer {:#x}, \
       div_id {:#x}, {:x?}, {:x?}",
        found.overlay_render,
        found.overlay_args,
        found.vec_push_any,
        found.modal_new,
        found.modal_into_any,
        found.modal_child_div,
        found.modal_footer_button,
        found.div_id,
        found.dismiss,
        found.layout,
    )
}
