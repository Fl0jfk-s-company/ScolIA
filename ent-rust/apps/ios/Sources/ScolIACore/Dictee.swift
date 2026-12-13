import Foundation

// Dictée de l'assistant (socle 30, CH9), miroir de `Dictee.kt`. La dictée se fait **sur l'appareil** : reconnaissance vocale locale
// seulement, aucun son n'est envoyé. Si l'appareil n'offre pas la reconnaissance locale, le bouton n'apparaît pas : on ne bascule
// jamais sur la reconnaissance en ligne. Seul le texte reconnu atterrit dans le champ, que la personne relit avant tout envoi.

public enum Dictee {
    public static let mention = "La dictée se fait sur votre appareil : le son n'est jamais envoyé. Relisez le texte avant de continuer."
    public static let indisponible = "La dictée sur l'appareil n'est pas disponible ici : écrivez votre texte."
    public static let permissionRefusee = "Le micro n'est pas autorisé : autorisez-le dans les réglages pour dicter."
    public static let enCours = "J'écoute…"

    private static func net(_ s: String) -> String {
        s.replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\r", with: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// Ajoute le texte dicté à la suite du texte déjà saisi, séparé par un seul espace ; un texte dicté vide ne change rien.
    public static func ajouter(_ base: String, _ dicte: String) -> String {
        let d = net(dicte)
        if d.isEmpty { return base }
        var b = base
        while let l = b.last, l.isWhitespace { b.removeLast() }
        return b.isEmpty ? d : "\(b) \(d)"
    }

    /// Pendant l'écoute, le texte partiel s'affiche sans modifier le champ : il ne s'y ajoute qu'à la fin.
    public static func apercu(_ base: String, _ partiel: String) -> String { ajouter(base, partiel) }
}
