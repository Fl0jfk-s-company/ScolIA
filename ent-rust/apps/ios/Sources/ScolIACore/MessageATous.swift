import Foundation

// « Message à tous » (socle 8, N9). Miroir de `MessageATous.kt`. Le serveur juge les droits, les blocages et le délai.

public extension Module {
    static let messageATous = Module(id: "message_a_tous", titre: "Message à tous", ordre: 245, symbole: "megaphone")
}

/// Corps de `POST /notifications/diffusions/apercu`.
public struct DemandeDiffusion: Encodable, Equatable, Sendable {
    public let titre: String
    public let texte: String
    public let audienceType: String
    public let audienceRef: String?
    public let cible: String
    public let canalPush: Bool
    public let canalEmail: Bool
    public let canalSms: Bool
    public let texteC0: Bool
    public init(titre: String, texte: String, audienceType: String, audienceRef: String? = nil, cible: String, canalPush: Bool = true, canalEmail: Bool = true, canalSms: Bool = false, texteC0: Bool = false) {
        self.titre = titre; self.texte = texte; self.audienceType = audienceType; self.audienceRef = audienceRef; self.cible = cible
        self.canalPush = canalPush; self.canalEmail = canalEmail; self.canalSms = canalSms; self.texteC0 = texteC0
    }
    enum CodingKeys: String, CodingKey {
        case titre, texte, audienceType = "audience_type", audienceRef = "audience_ref", cible
        case canalPush = "canal_push", canalEmail = "canal_email", canalSms = "canal_sms", texteC0 = "texte_c0"
    }
}

public struct DiffusionPreparee: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let titre: String
    public let texte: String
    public let statut: String
    public let empreinte: String
    public let nbPersonnes: Int
    public let nbExclus: Int
    public let nbNonJoignables: Int
    public let quatreYeux: Bool
    /// Vrai seulement pour un autre que l'auteur, qui a le droit de valider.
    public let peutValider: Bool?
    public let texteExterne: String
    public let bloquants: [String]
    public let avertissements: [String]
    public let remiseSimulee: Bool
}

public struct SuiviLecture: Decodable, Equatable, Sendable {
    public let transmis: Int
    public let lus: Int
    public let nonLus: Int
    public let nonJoignables: Int
    public let relancable: Bool
}

public struct ClasseDiffusion: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let libelle: String
}

private struct ConfirmationDiffusion: Encodable {
    let empreinte: String
}

public extension ApiClient {
    func diffusionsPreparees() async throws -> [DiffusionPreparee] { try await get("/notifications/diffusions") }

    func classesPourDiffusion(_ jour: String) async throws -> [ClasseDiffusion] { try await get("/referentiel/classes?jour=\(seg(jour))") }

    func apercuDiffusion(_ corps: DemandeDiffusion, cle: String? = nil) async throws -> DiffusionPreparee {
        try decoder(try await envoyer("POST", "/notifications/diffusions/apercu", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func confirmerDiffusion(_ id: String, empreinte: String, cle: String? = nil) async throws -> DiffusionPreparee {
        try decoder(try await envoyer("POST", "/notifications/diffusions/\(seg(id))/confirmer", corps: try Self.encodeur.encode(ConfirmationDiffusion(empreinte: empreinte)), cle: cle))
    }

    /// `valider`, `annuler`, `arreter` ou `relancer` (la relance revient « à confirmer »).
    func gesteDiffusion(_ id: String, _ geste: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/notifications/diffusions/\(seg(id))/\(geste)", corps: nil, cle: cle)
    }

    func suiviDiffusion(_ id: String) async throws -> SuiviLecture { try await get("/notifications/diffusions/\(seg(id))/suivi") }
}

public enum MessageATous {
    public static let declaration = DeclarationModule(.messageATous) { c in
        c.profil == .personnel && (c.a("notifications.diffuser") || c.a("notifications.diffusion.valider"))
    }

    public static let cibles: [(String, String)] = [("familles", "Les familles"), ("personnels", "Le personnel"), ("tous", "Tout le monde")]

    public static let messageCoupure = "Pas de réseau : vérifiez la liste des messages avant de recommencer."

    public static func erreur(titre: String, texte: String, classeChoisie: Bool, parClasse: Bool) -> String? {
        if titre.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { return "Donnez un titre." }
        if texte.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { return "Écrivez le message." }
        if parClasse && !classeChoisie { return "Choisissez la classe." }
        return nil
    }

    public static func libelleStatut(_ statut: String) -> String {
        switch statut {
        case "apercu": return "À confirmer"
        case "en_attente_validation": return "À valider"
        case "en_delai": return "Part bientôt"
        case "en_cours": return "En cours"
        case "terminee": return "Envoyé"
        case "suspendue": return "Suspendu"
        case "annulee": return "Annulé"
        default: return "Inconnu"
        }
    }

    public static func libelleBlocage(_ code: String) -> String {
        switch code {
        case "numero_de_telephone": return "Le texte contient un numéro de téléphone."
        case "montant": return "Le texte contient un montant."
        case "sante": return "Le texte parle de santé."
        case "discipline": return "Le texte parle de discipline."
        case "texte_trop_long": return "Le texte est trop long."
        case "texte_vide": return "Écrivez le message."
        default: return "À vérifier : \(code.replacingOccurrences(of: "_", with: " "))."
        }
    }

    /// Gestes que le serveur accepte selon le statut : couples (chemin, bouton).
    public static func gestes(_ statut: String, peutValider: Bool = true) -> [(String, String)] {
        switch statut {
        case "en_attente_validation": return peutValider ? [("valider", "Valider"), ("annuler", "Annuler")] : [("annuler", "Annuler")]
        case "en_delai": return [("annuler", "Annuler")]
        case "en_cours": return [("arreter", "Arrêter")]
        default: return []
        }
    }

    /// On ne confirme ni ne valide un message sans pouvoir le lire en entier.
    public static func aRelire(_ statut: String) -> Bool { statut == "apercu" || statut == "en_attente_validation" }

    public static func termine(_ statut: String) -> Bool { statut == "terminee" || statut == "suspendue" }

    public static func personnes(_ n: Int) -> String { n == 1 ? "1 personne" : "\(n) personnes" }
}
