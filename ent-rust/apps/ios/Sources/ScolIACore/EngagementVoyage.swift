import Foundation

// « Autorisation de voyage » (famille et élève majeur), miroir de `EngagementVoyage.kt` : accepter ou refuser l'engagement d'une sortie
// ou d'un voyage, pour son enfant (titulaire) ou pour soi-même (élève majeur : lui seul signe). Routes `GET /voyages-engagements`,
// `POST /voyages/{id}/engagement/{participant}/signer` (corps `{decision, prix_centimes}` : le prix **affiché** est renvoyé pour accepter
// une sortie à prix annoncé, sinon le serveur refuse), `POST /voyages/{id}/engagement/{participant}/opposition` (titulaire seulement).
// Le serveur juge tout (lien, majorité, sortie ouverte, `signable`, prix à jour). Jamais gardé hors ligne.

public struct EngagementVoyage: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { "\(sortieId)/\(participantId)" }
    public let sortieId: String
    public let participantId: String
    public let titre: String
    public let debut: String
    public let fin: String
    public let pointRendezVous: String?
    public let enfantPrenom: String
    /// `accepte`, `refuse` ou absent tant que rien n'est signé.
    public let decision: String?
    public let signable: Bool
    public let destinationLibelle: String?
    public let paiementModalites: String?
    /// Dernier prix annoncé aux familles, en centimes, par élève ; absent tant qu'aucun prix n'est figé.
    public let prixCentimes: Int64?
    /// Inscriptions closes : plus d'acceptation depuis l'appli (absent avec un serveur plus ancien).
    public let inscriptionsCloses: Bool?
    public init(sortieId: String, participantId: String, titre: String, debut: String, fin: String, pointRendezVous: String? = nil,
                enfantPrenom: String, decision: String? = nil, signable: Bool = false,
                destinationLibelle: String? = nil, paiementModalites: String? = nil, prixCentimes: Int64? = nil, inscriptionsCloses: Bool? = nil) {
        self.sortieId = sortieId; self.participantId = participantId; self.titre = titre; self.debut = debut; self.fin = fin
        self.pointRendezVous = pointRendezVous; self.enfantPrenom = enfantPrenom; self.decision = decision; self.signable = signable
        self.destinationLibelle = destinationLibelle; self.paiementModalites = paiementModalites; self.prixCentimes = prixCentimes
        self.inscriptionsCloses = inscriptionsCloses
    }
}

public struct DecisionEngagement: Encodable, Equatable, Sendable {
    public let decision: String
    /// Le prix vu par la personne : exigé pour accepter une sortie à prix annoncé (le serveur refuse si le prix a changé).
    public let prixCentimes: Int64?
}

public struct EtatEngagementVoyage: Decodable, Equatable, Sendable { public let etat: String }

public extension Module {
    static let engagementVoyage = Module(id: "engagementVoyage", titre: "Autorisation de voyage", ordre: 172, symbole: "signature")
}

public extension ApiClient {
    func engagementsVoyage() async throws -> [EngagementVoyage] { try await get("/voyages-engagements") }

    func signerEngagementVoyage(_ e: EngagementVoyage, decision: String, cle: String? = nil) async throws -> EtatEngagementVoyage {
        // Le prix affiché accompagne l'acceptation (pas le refus) : le serveur refuse si le prix a changé depuis.
        let corps = try Self.encodeur.encode(DecisionEngagement(decision: decision, prixCentimes: decision == "accepte" ? e.prixCentimes : nil))
        return try decoder(try await envoyer("POST", "/voyages/\(seg(e.sortieId))/engagement/\(seg(e.participantId))/signer", corps: corps, cle: cle))
    }

    /// Le titulaire s'oppose tant qu'il n'a pas signé : la direction tranche. 204.
    func opposerEngagementVoyage(_ e: EngagementVoyage, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/voyages/\(seg(e.sortieId))/engagement/\(seg(e.participantId))/opposition", corps: Data("{}".utf8), cle: cle)
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum EngagementVoyageEcran {
    /// Les familles et les élèves ; le serveur ne renvoie que les enfants dont la personne est titulaire, ou l'élève majeur lui-même.
    public static let declaration = DeclarationModule(.engagementVoyage) { $0.profil == .famille || $0.profil == .eleve }

    public static let accepte = "Autorisation donnée."
    public static let refuse = "Participation refusée."
    public static let aucun = "Aucune autorisation de voyage à donner."
    public static let opposition = "Votre opposition est transmise à la direction."
    public static let mentionOpposition = "Votre opposition bloque l'inscription jusqu'à la décision de la direction. L'autre responsable n'est pas prévenu de votre position."
    public static let mentionWeb = "Les paiements et les pièces du voyage se règlent sur le web."

    public static func libelleDecision(_ d: String?) -> String {
        switch d {
        case "accepte": return "Autorisation donnée"
        case "refuse": return "Participation refusée"
        default: return "En attente de votre réponse"
        }
    }

    /// « 12/10/2026 », jour de Paris de l'instant UTC envoyé par le serveur ; un format inattendu est rendu tel quel.
    public static func dateFr(_ iso: String) -> String {
        guard let d = ColleCpge.instant(iso) else { return iso }
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = "dd/MM/yyyy"
        return f.string(from: d)
    }

    public static func periode(_ e: EngagementVoyage) -> String {
        let d = dateFr(e.debut), f = dateFr(e.fin)
        return d == f ? "le \(d)" : "du \(d) au \(f)"
    }

    public static func titre(_ e: EngagementVoyage) -> String { "\(e.titre) · \(e.enfantPrenom)" }

    /// À signer d'abord, puis par date de début ; ordre stable.
    public static func trier(_ l: [EngagementVoyage]) -> [EngagementVoyage] {
        l.sorted { a, b in
            if a.signable != b.signable { return a.signable }
            if a.debut != b.debut { return a.debut < b.debut }
            if a.enfantPrenom != b.enfantPrenom { return a.enfantPrenom < b.enfantPrenom }
            return a.participantId < b.participantId
        }
    }

    /// `45000` devient « Participation : 450,00 € par élève » ; rien tant qu'aucun prix n'est annoncé.
    public static func libellePrix(_ e: EngagementVoyage) -> String? {
        e.prixCentimes.map { "Participation : \(Voyages.euros($0)) par élève" }
    }

    public static func libellePaiement(_ e: EngagementVoyage) -> String? {
        guard let m = e.paiementModalites, !m.isEmpty else { return nil }
        return "Paiement : \(m)"
    }

    /// Phrase du dialogue de confirmation : ce que la personne accepte, prix compris.
    public static func resumeConfirmation(_ e: EngagementVoyage) -> String {
        ["\(titre(e)), \(periode(e)).", libellePrix(e)].compactMap { $0 }.joined(separator: " ")
    }

    /// Seul un titulaire s'oppose (l'élève majeur signe ou refuse lui-même, sans autre responsable à départager).
    public static func peutOpposer(_ profil: Profil, _ e: EngagementVoyage) -> Bool { profil == .famille && e.signable }

    public static func intentionOpposition(_ e: EngagementVoyage) -> String { famille(e) + "opposition" }

    public static func phrase(_ decision: String) -> String { decision == "accepte" ? accepte : refuse }

    public static func famille(_ e: EngagementVoyage) -> String { "engagement-voyage:\(e.sortieId):\(e.participantId):" }

    /// Le prix accepté fait partie de l'intention : un accord au nouveau prix n'est jamais le renvoi de l'ancien.
    public static func intention(_ e: EngagementVoyage, _ decision: String) -> String {
        guard decision == "accepte", let prix = e.prixCentimes else { return famille(e) + decision }
        return famille(e) + decision + ":\(prix)"
    }
}
