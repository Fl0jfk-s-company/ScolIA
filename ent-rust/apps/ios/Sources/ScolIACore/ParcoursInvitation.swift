import Foundation

/// Logique d'écran de l'acceptation d'une invitation d'agent (MB3c), sans aucune règle de droit : le serveur décide de
/// tout. Mêmes noms et mêmes cas que côté Kotlin (`ParcoursInvitation`).
public enum ParcoursInvitation {
    public static let motDePasseMin = 12
    private static let longueurJeton = 96

    public enum Parcours: Equatable, Sendable {
        /// Identité existante : se connecter avec ce compte, puis confirmer le rattachement.
        case rattacher
        /// Nouvelle identité : mot de passe choisi (adresse et nom en plus pour une invitation par QR code).
        case creer(parQr: Bool)
    }

    public enum Saisie: Equatable, Sendable {
        case ok(InvitationAgentAcceptation)
        case refus(String)
    }

    /// Forme exacte du jeton émis par le serveur (96 caractères hexadécimaux minuscules) ; sinon, lien incomplet.
    public static func jetonValide(_ brut: String?) -> Bool {
        guard let t = brut?.trimmingCharacters(in: .whitespacesAndNewlines) else { return false }
        return t.count == longueurJeton && t.utf8.allSatisfy { ($0 >= 0x30 && $0 <= 0x39) || ($0 >= 0x61 && $0 <= 0x66) }
    }

    public static func parcours(_ a: InvitationAgentApercu) -> Parcours {
        a.identiteExistante ? .rattacher : .creer(parQr: a.canal == "qr")
    }

    /// Contrôle de confort d'une création de compte ; le serveur reste l'autorité.
    public static func saisieCreation(parQr: Bool, motDePasse: String, confirmation: String, email: String, nom: String) -> Saisie {
        if motDePasse.unicodeScalars.count < motDePasseMin { return .refus("Le mot de passe doit contenir au moins 12 caractères.") }
        if motDePasse != confirmation { return .refus("Les deux mots de passe ne sont pas identiques.") }
        if !parQr { return .ok(InvitationAgentAcceptation(motDePasse: motDePasse)) }
        let e = email.trimmingCharacters(in: .whitespacesAndNewlines)
        let parts = e.split(separator: "@", maxSplits: 1, omittingEmptySubsequences: false)
        let local = parts.first.map(String.init) ?? ""
        let domaine = parts.count > 1 ? String(parts[1]) : ""
        if local.isEmpty || !domaine.contains(".") || e.contains(where: { $0.isWhitespace }) {
            return .refus("Saisissez une adresse e-mail valide.")
        }
        let n = nom.trimmingCharacters(in: .whitespacesAndNewlines)
        if n.isEmpty { return .refus("Saisissez votre nom.") }
        return .ok(InvitationAgentAcceptation(motDePasse: motDePasse, email: e, nomAffiche: n))
    }

    public static func rattachement() -> InvitationAgentAcceptation {
        InvitationAgentAcceptation(confirmerRattachement: true)
    }
}
