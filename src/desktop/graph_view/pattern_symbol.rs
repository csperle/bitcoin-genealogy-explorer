use super::theme;
use bitcoin_genealogy_explorer::transaction_pattern::TransactionPatternKind;
use eframe::egui::{Painter, Pos2, Stroke, vec2};

pub(super) fn paint(painter: &Painter, center: Pos2, scale: f32, kind: TransactionPatternKind) {
    use TransactionPatternKind::*;

    let stroke = Stroke::new(1.5 * scale, theme::MUTED);
    let point = |(x, y)| center + vec2(x, y) * scale;
    let line = |a, b| {
        painter.line_segment([point(a), point(b)], stroke);
    };
    let arrow = |x, y| {
        line((x, y), (x - 2.5, y - 2.0));
        line((x, y), (x - 2.5, y + 2.0));
    };
    let branch = |y| {
        line((-5.0, 0.0), (1.0, y));
        line((1.0, y), (9.0, y));
        arrow(9.0, y);
    };
    match kind {
        MultiplePayment | BatchPayment => {
            line((-9.0, 0.0), (-5.0, 0.0));
            if kind == BatchPayment {
                for y in [-7.5, -2.5, 2.5, 7.5] {
                    branch(y);
                }
            } else {
                branch(-5.0);
                branch(5.0);
            }
        }
        SmallConsolidation | Consolidation | ManyInputPayment => {
            for y in [-6.0, 0.0, 6.0] {
                line((-9.0, y), (-2.0, 0.0));
            }
            if kind == ManyInputPayment {
                for y in [-5.0, 5.0] {
                    line((-2.0, 0.0), (3.0, y));
                    line((3.0, y), (9.0, y));
                    arrow(9.0, y);
                }
            } else {
                line((-2.0, 0.0), (9.0, 0.0));
                arrow(9.0, 0.0);
            }
        }
        Split => {
            for x in [-9.0, -2.0, 5.0] {
                for y in [-5.0, 5.0] {
                    line((x, y), (x + 4.0, y));
                }
                for edge in [x, x + 4.0] {
                    line((edge, -5.0), (edge, 5.0));
                }
            }
        }
        EqualAmounts => {
            for x in [-9.0, 2.0] {
                for y in [-2.5, 2.5] {
                    line((x, y), (x + 7.0, y));
                }
            }
        }
        Complex => {
            for y in [-5.0, 5.0] {
                line((-9.0, -y), (-5.0, -y));
                line((-5.0, -y), (5.0, y));
                line((5.0, y), (9.0, y));
                arrow(9.0, y);
            }
        }
        DataOutput => {
            let outline = [
                (-5.5, -7.0),
                (1.5, -7.0),
                (5.5, -3.0),
                (5.5, 7.0),
                (-5.5, 7.0),
                (-5.5, -7.0),
            ];
            for &[a, b] in outline.array_windows() {
                line(a, b);
            }
            for y in [0.0, 3.0] {
                line((-3.0, y), (3.0, y));
            }
        }
        SingleTransfer | StandardPayment => {}
    }
}
