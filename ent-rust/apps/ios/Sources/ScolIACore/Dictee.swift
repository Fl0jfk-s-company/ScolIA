import Foundation

/// Dictée d'une demande à l'assistant (socle 30, AST-102), miroir de `Dictee.kt` : reconnaissance **sur l'appareil seulement**,
/// aucun son n'est envoyé ; le texte reconnu s'ajoute à la saisie et reste modifiable avant tout envoi.
public enum Dictee {
    public static let bouton = "Dicter"
    public static let arreter = "Arrêter la dictée"
    public static let refus = "Sans accès au micro, la dictée n'est pas possible. Vous pouvez écrire."

    public static func ajouter(_ saisie: String, _ dicte: String, max: Int) -> String {
        let d = dicte.trimmingCharacters(in: .whitespacesAndNewlines)
        if d.isEmpty { return saisie }
        var base = saisie
        while let c = base.last, c.isWhitespace { base.removeLast() }
        return String((base.isEmpty ? d : "\(base) \(d)").prefix(max))
    }
}
