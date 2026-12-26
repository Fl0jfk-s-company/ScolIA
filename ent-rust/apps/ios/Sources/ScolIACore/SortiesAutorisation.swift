import Foundation

// « Sorties : autorisations » (socle 42, lots VE-A et VE-A2, côté famille), miroir d'`SortiesAutorisation.kt` : le titulaire lit
// l'invitation d'une sortie pour son enfant, accepte ou refuse, ou signale son désaccord avec l'autre responsable (la direction
// tranche). Suite de « Sorties et voyages » (`Sorties.swift`, lecture du détail).
// Routes : `GET /voyages-engagements`, `GET /voyages/{id}/engagement/{participant}` (ouvre l'invitation : le serveur trace la
// lecture), `POST …/signer` (`{decision: accepte|refuse}`) et `POST …/opposition` (204). Détail : `GET /voyages/famille/{id}`.
// Le serveur juge tout (titulaire de l'enfant, campagne ouverte, une seule décision par titulaire, autorité parentale) et ne
// dit jamais à un titulaire ce que l'autre a décidé : l'appli n'en montre rien. Rien en cache hors ligne. L'ajout au
// calendrier (.ics) et les paiements restent sur le web.

/// Une invitation de sortie pour un enfant du compte : trame fixe.
public struct EngagementSortie: Decodable, Equatable, Sendable, Identifiable {
    public let sortieId: String
    public let participantId: String
    public let titre: String
    /// Instants UTC (ISO 8601).
    public let debut: String
    public let fin: String
    public let pointRendezVous: String?
    public let enfantPrenom: String
    /// `accepte`, `refuse` ou absent tant que rien n'est signé.
    public let decision: String?
    /// Une décision est possible (campagne ouverte, rien de signé par ce titulaire).
    public let signable: Bool?
    public let destinationLibelle: String?
    /// Participation demandée par élève, en centimes ; absente si aucun prix n'est annoncé.
    public let prixCentimes: Int64?
    public let paiementModalites: String?
    public var id: String { "\(sortieId)|\(participantId)" }
    public init(sortieId: String, participantId: String, titre: String, debut: String, fin: String, pointRendezVous: String? = nil, enfantPrenom: String, decision: String? = nil, signable: Bool? = false, destinationLibelle: String? = nil, prixCentimes: Int64? = nil, paiementModalites: String? = nil) {
        self.sortieId = sortieId; self.participantId = participantId; self.titre = titre; self.debut = debut; self.fin = fin
        self.pointRendezVous = pointRendezVous; self.enfantPrenom = enfantPrenom; self.decision = decision; self.signable = signable
        self.destinationLibelle = destinationLibelle; self.prixCentimes = prixCentimes; self.paiementModalites = paiementModalites
    }
}

struct DecisionEngagementBody: Encodable {
    let decision: String
    /// Prix affiché à la famille : le serveur refuse l'accord si le prix a changé depuis.
    let prixCentimes: Int64?
}

public struct EtatEngagement: Decodable, Equatable, Sendable {
    public let etat: String?
    public init(etat: String? = "") { self.etat = etat }
}

public extension Module {
    static let sortiesAutorisation = Module(id: "sortiesAutorisation", titre: "Sorties : autorisations", ordre: 174, symbole: "doc.text")
}

public extension ApiClient {
    /// `GET /voyages-engagements` : les invitations de sortie des enfants du compte.
    func engagementsSorties() async throws -> [EngagementSortie] { try await get(SortiesAutorisation.cheminListe) }

    /// Ouvre l'invitation (le serveur trace la lecture ; « introuvable » si l'enfant n'est pas le sien).
    func lireEngagementSortie(_ e: EngagementSortie) async throws -> EngagementSortie { try await get(SortiesAutorisation.cheminLire(e)) }

    /// Signe `accepte` ou `refuse` pour l'enfant ; une seule décision par titulaire (le serveur refuse la seconde).
    func signerEngagementSortie(_ e: EngagementSortie, decision: String, cle: String? = nil) async throws -> EtatEngagement {
        try decoder(try await envoyer("POST", SortiesAutorisation.cheminSigner(e), corps: try Self.encodeur.encode(DecisionEngagementBody(decision: decision, prixCentimes: decision == SortiesAutorisation.accepter ? e.prixCentimes : nil)), cle: cle))
    }

    /// S'oppose à l'inscription (désaccord avec l'autre responsable) : la direction tranche. Réponse vide (204).
    func opposerEngagementSortie(_ e: EngagementSortie, cle: String? = nil) async throws {
        _ = try await envoyer("POST", SortiesAutorisation.cheminOpposition(e), corps: Data("{}".utf8), cle: cle)
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum SortiesAutorisation {
    public static let declaration = DeclarationModule(.sortiesAutorisation) { $0.profil == .famille }

    public static let cheminListe = "/voyages-engagements"

    public static let accepter = "accepte"
    public static let refuser = "refuse"

    public static let aucune = "Aucune autorisation de sortie n'est attendue pour le moment."
    public static let accepte = "Votre accord est enregistré."
    public static let refuse = "Votre refus est enregistré."
    public static let oppose = "Votre opposition est transmise à la direction."
    public static let noteOpposition = "Votre opposition bloque l'inscription de votre enfant jusqu'à la décision de la direction. L'autre responsable n'est pas prévenu de votre position."
    /// Message unique en cas de refus de l'opposition : le texte du serveur laisserait deviner la position de l'autre responsable.
    public static let echecOpposition = "Votre opposition n'a pas pu être enregistrée. Si vous refusez la sortie, utilisez « Je refuse »."
    public static let mentionWeb = "L'ajout au calendrier et les paiements se font sur le web."
    public static let detailIndisponible = "Le détail de la sortie n'est pas disponible pour le moment."

    private static func base(_ sortieId: String, _ participantId: String) -> String { "/voyages/\(seg(sortieId))/engagement/\(seg(participantId))" }

    public static func cheminLire(_ e: EngagementSortie) -> String { base(e.sortieId, e.participantId) }
    public static func cheminSigner(_ e: EngagementSortie) -> String { base(e.sortieId, e.participantId) + "/signer" }
    public static func cheminOpposition(_ e: EngagementSortie) -> String { base(e.sortieId, e.participantId) + "/opposition" }

    /// Une décision reste à prendre.
    public static func aSigner(_ e: EngagementSortie) -> Bool { e.signable == true && e.decision == nil }

    public static func nombreASigner(_ l: [EngagementSortie]) -> Int { l.filter(aSigner).count }

    /// À signer d'abord, puis par date de départ, prénom et identifiant (ordre stable).
    public static func ordonner(_ l: [EngagementSortie]) -> [EngagementSortie] {
        l.sorted { a, b in
            if aSigner(a) != aSigner(b) { return aSigner(a) }
            if a.debut != b.debut { return a.debut < b.debut }
            if a.enfantPrenom != b.enfantPrenom { return a.enfantPrenom < b.enfantPrenom }
            return a.participantId < b.participantId
        }
    }

    /// « Accepté », « Refusé », « À signer » ou « En attente de l'établissement » (campagne pas encore ouverte ou close).
    public static func libelleDecision(_ e: EngagementSortie) -> String {
        switch e.decision {
        case "accepte": return "Accepté"
        case "refuse": return "Refusé"
        default: return e.signable == true ? "À signer" : "En attente de l'établissement"
        }
    }

    /// « Musée — Léa ».
    public static func titre(_ e: EngagementSortie) -> String { "\(e.titre) — \(e.enfantPrenom)" }

    /// « Participation : 120,00 € par élève », ou rien si aucun prix n'est annoncé.
    public static func prix(_ e: EngagementSortie) -> String? {
        e.prixCentimes.map { "Participation : \(FacturesFamille.euros($0)) par élève" }
    }

    /// Période, destination, rendez-vous, prix et paiement en lignes courtes.
    public static func lignes(_ e: EngagementSortie) -> [String] {
        var l = [Sorties.periode(e.debut, e.fin)]
        if let d = e.destinationLibelle?.trimmingCharacters(in: .whitespacesAndNewlines), !d.isEmpty { l.append(d) }
        if let r = e.pointRendezVous?.trimmingCharacters(in: .whitespacesAndNewlines), !r.isEmpty { l.append("Rendez-vous : \(r)") }
        if let p = prix(e) { l.append(p) }
        if let m = e.paiementModalites?.trimmingCharacters(in: .whitespacesAndNewlines), !m.isEmpty { l.append("Paiement : \(m)") }
        return l
    }

    /// Question posée avant de signer ; le geste vaut signature.
    public static func questionSignature(_ e: EngagementSortie, decision: String) -> String {
        let verbe = decision == accepter ? "autorisez" : "refusez"
        let montant = decision == accepter ? prix(e).map { "\($0). " } ?? "" : ""
        return "Vous \(verbe) \(e.enfantPrenom) à participer à « \(e.titre) » (\(Sorties.periode(e.debut, e.fin))). \(montant)La décision est définitive : elle ne peut plus être modifiée depuis l'appli."
    }

    public static func messageSucces(_ decision: String) -> String { decision == accepter ? accepte : refuse }

    /// Un accord porte sur un prix : si le prix change, c'est une autre intention (autre clé).
    public static func intention(_ verbe: String, _ e: EngagementSortie) -> String {
        let montant = verbe == accepter ? e.prixCentimes.map { ":\($0)" } ?? "" : ""
        return "sortie-autorisation-\(verbe):\(e.sortieId):\(e.participantId)\(montant)"
    }
}
