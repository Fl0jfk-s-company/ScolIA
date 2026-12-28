import Foundation

// MARK: Notifications push : ce que montre et ce que fait un toucher (miroir de `OuverturePush.kt`)
// Le serveur (`ent-db/src/notifications.rs`, `donnees_ouverture_push`) n'envoie aux téléphones qu'un texte neutre et un
// nom d'écran (`cible`, sous la clé `scolia` du message APNs). Aucun nom, aucune note, aucun montant : un téléphone
// verrouillé ne révèle rien. Le détail se lit dans l'appli, après déverrouillage.

public enum OuverturePush {
    public static let cle = "cible"
    /// Clé du message APNs qui porte les données (`aps` est réservée à Apple).
    public static let cleApns = "scolia"
    public static let titre = "Message de l'établissement"
    public static let texte = "Nouveau message — ouvrez ScolIA pour le lire."

    /// Écran visé : la messagerie pour un message, les fils de classe pour les leurs, sinon la liste de mes notifications. Toute autre valeur est ignorée.
    public static func module(_ cible: String?) -> Module {
        switch cible?.trimmingCharacters(in: .whitespaces) {
        case "messagerie": return .messagerie
        case "fils_classe": return .filsClasse
        default: return .notifications
        }
    }

    /// Écran réellement disponible pour cette personne (la messagerie peut ne pas lui être ouverte).
    public static func moduleDans(_ cible: String?, _ disponibles: [Module]) -> Module? {
        let voulu = module(cible)
        return disponibles.first { $0.id == voulu.id } ?? disponibles.first { $0.id == Module.notifications.id }
    }

    /// Cible portée par le message reçu (`userInfo` d'une notification touchée).
    public static func cible(userInfo: [AnyHashable: Any]) -> String? {
        (userInfo[cleApns] as? [String: Any])?[cle] as? String
    }

    /// Jeton d'appareil APNs en hexadécimal, comme l'attend le serveur.
    public static func jetonHex(_ donnees: Data) -> String {
        donnees.map { String(format: "%02x", $0) }.joined()
    }
}
