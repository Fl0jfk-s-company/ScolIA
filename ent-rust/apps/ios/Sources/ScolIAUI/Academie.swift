#if os(iOS)
import SwiftUI

/// Jetons « Académie » : mêmes valeurs que `ent-rust/web/crates/ent-web-ui/style/ui.css`
/// (source : docs/DESIGN_SYSTEM_SCOLIA.md). Ne pas modifier une valeur ici sans la changer dans ui.css.
public enum Academie {
    public static let marbre = Color(red: 0xF3 / 255, green: 0xF0 / 255, blue: 0xE8 / 255)
    public static let marbreCarrare = Color(red: 0xF6 / 255, green: 0xF3 / 255, blue: 0xEC / 255)
    public static let albatre = Color.white
    public static let basalte = Color(red: 0x1E / 255, green: 0x20 / 255, blue: 0x24 / 255)
    public static let pierre = Color(red: 0x5A / 255, green: 0x56 / 255, blue: 0x4C / 255)
    public static let lapis = Color(red: 0x23 / 255, green: 0x39 / 255, blue: 0x7A / 255)
    public static let or = Color(red: 0xA9 / 255, green: 0x84 / 255, blue: 0x3F / 255)
    public static let bronze = Color(red: 0x7A / 255, green: 0x5C / 255, blue: 0x30 / 255)
    public static let veine = Color(red: 0xCF / 255, green: 0xC8 / 255, blue: 0xB8 / 255)
    public static let present = Color(red: 0x3F / 255, green: 0x6B / 255, blue: 0x45 / 255)
    public static let absent = Color(red: 0x8A / 255, green: 0x3B / 255, blue: 0x1E / 255)
    public static let retard = Color(red: 0x8A / 255, green: 0x5A / 255, blue: 0x00 / 255)
    public static let justifie = Color(red: 0x6B / 255, green: 0x2D / 255, blue: 0x5C / 255)

    /// Coins à 4 pt partout.
    public static let rayon: CGFloat = 4
}
#endif
