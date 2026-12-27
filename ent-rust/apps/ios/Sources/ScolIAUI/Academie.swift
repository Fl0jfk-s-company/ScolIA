#if os(iOS)
import CoreText
import SwiftUI
import UIKit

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

    // MARK: - Polices (DESIGN_SYSTEM_SCOLIA.md §2)

    /// Déclare les polices embarquées (une seule fois). Sans Info.plist : `project.yml` le régénère.
    private static let enregistrement: Void = {
        for url in Bundle.module.urls(forResourcesWithExtension: "ttf", subdirectory: nil) ?? [] {
            CTFontManagerRegisterFontsForURL(url as CFURL, .process, nil)
        }
    }()

    public static func enregistrerPolices() {
        _ = enregistrement
    }

    /// Police d'un style de texte du système : titres en Cormorant Garamond, le reste en Inter.
    /// La taille suit toujours le réglage « taille du texte » de l'appareil (`relativeTo`).
    public static func police(_ style: Font.TextStyle) -> Font {
        enregistrerPolices()
        let (nom, taille) = choix(style)
        return Font.custom(nom, size: taille, relativeTo: style)
    }

    private static func choix(_ style: Font.TextStyle) -> (String, CGFloat) {
        let titre = "CormorantGaramondLight-SemiBold"
        switch style {
        case .largeTitle: return (titre, 40)
        case .title: return (titre, 33)
        case .title2: return (titre, 27)
        case .title3: return (titre, 24)
        case .headline: return ("Inter-SemiBold", 17)
        case .callout: return ("Inter-Regular", 16)
        case .subheadline: return ("Inter-Regular", 15)
        case .footnote: return ("Inter-Regular", 13)
        case .caption: return ("Inter-Regular", 12)
        case .caption2: return ("Inter-Regular", 11)
        default: return ("Inter-Regular", 17)
        }
    }

    /// Titres de barre de navigation en Cormorant Garamond (UIKit : SwiftUI ne sait pas le faire).
    @MainActor
    public static func appliquerBarres() {
        enregistrerPolices()
        let barre = UINavigationBar.appearance()
        if let grand = UIFont(name: "CormorantGaramondLight-SemiBold", size: 38) {
            barre.largeTitleTextAttributes = [.font: UIFontMetrics(forTextStyle: .largeTitle).scaledFont(for: grand)]
        }
        if let petit = UIFont(name: "CormorantGaramondLight-SemiBold", size: 21) {
            barre.titleTextAttributes = [.font: UIFontMetrics(forTextStyle: .headline).scaledFont(for: petit)]
        }
    }
}
#endif
