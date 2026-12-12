//! The deterministic SVG rendering of a replay (M2-9, issue #21):
//! one row per span in opening order, one rectangle per span, laid
//! out once and for all - the front embeds this SVG, it never
//! redoes the layout (ADR-0104, draft). The layout depends on the
//! replay only: the same trace renders to the same SVG, byte for
//! byte.

use crate::replay::Replay;
use lisage_core::trace::SpanKind;

/// The double-quote character used to quote the SVG attributes.
const QUOTE: char = '"';
/// The height of one span row.
const HEIGHT_ROW: usize = 30;
/// The width of one event step.
const WIDTH_STEP: usize = 14;
/// The left margin of the frame.
const MARGIN_LEFT: usize = 48;
/// The top margin of the frame.
const MARGIN_TOP: usize = 32;
/// The height of one span rectangle.
const HEIGHT_SPAN: usize = 20;
/// The minimal width of one span rectangle.
const WIDTH_SPAN: usize = 56;
/// The corner radius of one span rectangle.
const RADIUS_RECT: usize = 4;
/// The horizontal padding of one span label.
const LABEL_PAD_X: usize = 4;
/// The vertical offset of one span label from the rectangle top.
const LABEL_PAD_Y: usize = 14;

/// Escapes the XML specials of one text.
fn escape_xml(text: &str) -> String {
    let mut out = String::new();
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(character),
        }
    }
    out
}

/// Renders the timeline of one replay: one row per span, the
/// rectangle spanning from the opening event to the closing event.
pub fn render_svg(replay: &Replay) -> String {
    let rows = replay.spans.len();
    let last = replay
        .spans
        .iter()
        .map(|record| record.closed_at)
        .max()
        .unwrap_or(0);
    let width = MARGIN_LEFT + (last + 1) * WIDTH_STEP + MARGIN_LEFT;
    let height = MARGIN_TOP + rows * HEIGHT_ROW + MARGIN_TOP;
    let mut out = format!(
        "<svg xmlns={q}http://www.w3.org/2000/svg{q} width={q}{width}{q} height={q}{height}{q}>",
        q = QUOTE
    );
    out.push_str("<title>lisage trace v1</title>");
    for (row, record) in replay.spans.iter().enumerate() {
        let x = MARGIN_LEFT + record.opened_at * WIDTH_STEP;
        let y = MARGIN_TOP + row * HEIGHT_ROW;
        let span_width = WIDTH_SPAN.max((record.closed_at - record.opened_at) * WIDTH_STEP);
        let kind = match record.kind {
            SpanKind::Op => "op",
            SpanKind::Visit => "visit",
            SpanKind::Fire => "fire",
        };
        let rect = format!(
            "<rect x={q}{x}{q} y={q}{y}{q} width={q}{span_width}{q}",
            q = QUOTE
        ) + &format!(
            " height={q}{HEIGHT_SPAN}{q} rx={q}{RADIUS_RECT}{q}/>",
            q = QUOTE
        );
        out.push_str(&rect);
        let label = escape_xml(&format!("{kind} {}", record.span.0));
        let label_x = x + LABEL_PAD_X;
        let label_y = y + LABEL_PAD_Y;
        let text = format!("<text x={q}{label_x}{q} y={q}{label_y}{q}>", q = QUOTE)
            + &format!("{label}</text>");
        out.push_str(&text);
    }
    out.push_str("</svg>");
    out
}

#[cfg(test)]
mod tests {
    use super::{QUOTE, render_svg};
    use crate::replay::replay;
    use lisage_core::interface::NodeId;
    use lisage_core::trace::{SpanId, SpanKind, TraceEvent, TraceVal};

    fn sample() -> Vec<TraceEvent> {
        let span = Some(SpanId(1));
        vec![
            TraceEvent::SpanOpen {
                span: SpanId(1),
                kind: SpanKind::Op,
                lane: 0,
            },
            TraceEvent::VisitEntry {
                node: NodeId(1),
                span,
            },
            TraceEvent::VisitExit {
                node: NodeId(1),
                result: NodeId(1),
                span,
            },
            TraceEvent::Synthesized {
                node: NodeId(1),
                value: TraceVal::integer(1),
                span,
            },
            TraceEvent::SpanClose { span: SpanId(1) },
            TraceEvent::SpanOpen {
                span: SpanId(2),
                kind: SpanKind::Fire,
                lane: 0,
            },
            TraceEvent::LocalFire {
                number: 1,
                level: 1,
                before: NodeId(1),
                image: NodeId(2),
                merged: NodeId(3),
                span: None,
            },
            TraceEvent::SpanClose { span: SpanId(2) },
        ]
    }

    #[test]
    fn the_svg_is_deterministic() {
        let events = sample();
        let replayed = replay(&events).expect("the sample replays");
        assert_eq!(
            render_svg(&replayed),
            render_svg(&replayed),
            "the layout never wavers"
        );
    }

    #[test]
    fn the_svg_draws_one_rect_per_span() {
        let events = sample();
        let replayed = replay(&events).expect("the sample replays");
        let svg = render_svg(&replayed);
        assert_eq!(
            svg.matches("<rect").count(),
            replayed.spans.len(),
            "one rect per span"
        );
    }

    #[test]
    fn the_empty_replay_pins_its_frame() {
        let replayed = replay(&[]).expect("the empty trace replays");
        let expected = format!("<svg xmlns={q}http://www.w3.org/2000/svg{q}", q = QUOTE)
            + &format!(" width={q}110{q} height={q}64{q}>", q = QUOTE)
            + "<title>lisage trace v1</title>"
            + "</svg>";
        assert_eq!(
            render_svg(&replayed),
            expected,
            "the empty replay pins its frame"
        );
    }
}
