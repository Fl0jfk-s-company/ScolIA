import Foundation

// « Plan de paiement » (socle 25, P6b, famille), miroir de `PlansPaiement.kt` : demander un paiement en mensualités, lire le texte
// exact d'un plan proposé, le signer (empreinte du texte lu) ou le refuser. Sources : `ent-types/src/paiements_plans.rs` ; routes
// `GET /paiements/mes-plans`, `POST …/demande`, `POST …/{id}/signature`, `POST …/{id}/refus`. Le serveur décide de tout (payeur du
// foyer, montant, échéancier, statut). Jamais gardé hors ligne.

public struct EcheancePlanApurement: Decodable, Equatable, Sendable {
    public let rang: Int
    public let dateEcheance: String
    public let montantCentimes: Int64
    public let manqueeLe: String?
}

public struct PlanApurement: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let numero: Int64
    public let foyerId: String
    public let foyer: String
    /// `demande`, `propose`, `actif`, `revocation_proposee`, `termine`, `revoque`, `refuse`.
    public let statut: String
    public let totalCentimes: Int64
    public let nbEcheances: Int
    public let texte: String
    public let texteSha256: String
    public let signeLe: String?
    public let echeances: [EcheancePlanApurement]
    public init(id: String, numero: Int64 = 0, foyerId: String, foyer: String = "", statut: String, totalCentimes: Int64 = 0,
                nbEcheances: Int = 0, texte: String = "", texteSha256: String = "", signeLe: String? = nil, echeances: [EcheancePlanApurement] = []) {
        self.id = id; self.numero = numero; self.foyerId = foyerId; self.foyer = foyer; self.statut = statut
        self.totalCentimes = totalCentimes; self.nbEcheances = nbEcheances; self.texte = texte; self.texteSha256 = texteSha256
        self.signeLe = signeLe; self.echeances = echeances
    }
}

public struct DemandePlanSaisie: Encodable, Equatable, Sendable {
    public let foyerId: String
    public let nbEcheances: Int
    public let premiereEcheance: String
    public init(foyerId: String, nbEcheances: Int, premiereEcheance: String) {
        self.foyerId = foyerId; self.nbEcheances = nbEcheances; self.premiereEcheance = premiereEcheance
    }
}

public struct SignaturePlanSaisie: Encodable, Equatable, Sendable {
    public let texteSha256: String
}

public extension Module {
    static let plansPaiement = Module(id: "plansPaiement", titre: "Plan de paiement", ordre: 149, symbole: "calendar.badge.clock")
}

public extension ApiClient {
    func mesPlansApurement() async throws -> [PlanApurement] { try await get("/paiements/mes-plans") }

    func demanderPlan(_ corps: DemandePlanSaisie, cle: String? = nil) async throws -> PlanApurement {
        try decoder(try await envoyer("POST", "/paiements/mes-plans/demande", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    /// Signe le texte exact lu : l'empreinte est celle que le serveur a envoyée avec le plan.
    func signerPlan(_ p: PlanApurement, cle: String? = nil) async throws -> PlanApurement {
        let corps = try Self.encodeur.encode(SignaturePlanSaisie(texteSha256: p.texteSha256))
        return try decoder(try await envoyer("POST", "/paiements/mes-plans/\(seg(p.id))/signature", corps: corps, cle: cle))
    }

    func refuserPlan(_ id: String, cle: String? = nil) async throws -> PlanApurement {
        try decoder(try await envoyer("POST", "/paiements/mes-plans/\(seg(id))/refus", corps: Data("{}".utf8), cle: cle))
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum PlansPaiement {
    /// Les familles : le serveur vérifie que la personne est payeur du foyer.
    public static let declaration = DeclarationModule(.plansPaiement) { $0.profil == .famille }

    public static let mensualitesMin = 2
    public static let mensualitesMax = 36

    public static let demandee = "Votre demande est transmise. Un plan vous sera proposé à lire et à signer."
    public static let signe = "Plan signé. Aucune relance tant que vous respectez les mensualités."
    public static let refuse = "Plan refusé."
    public static let aucun = "Aucun plan de paiement."
    public static let mentionSignature = "En signant, vous reconnaissez devoir ces sommes aux dates indiquées. Signez seulement après lecture."
    public static let mentionDemande = "Vous avez du mal à régler en une fois ? Demandez un paiement en plusieurs mensualités : rien n'est engagé tant que vous n'avez pas signé."

    public static func libelleStatut(_ statut: String) -> String {
        switch statut {
        case "demande": return "Demande en cours d'examen"
        case "propose": return "Plan proposé : à lire, puis signer ou refuser"
        case "actif", "revocation_proposee": return "Plan en cours : aucune relance pendant qu'il est respecté"
        case "termine": return "Plan soldé"
        case "revoque": return "Plan terminé : contactez l'établissement"
        case "refuse": return "Plan refusé"
        default: return "Plan"
        }
    }

    /// Seul un plan « proposé » se signe ou se refuse.
    public static func aSigner(_ p: PlanApurement) -> Bool { p.statut == "propose" }

    /// Plans à montrer : tous sauf les refusés et soldés, les plus récents (numéro) d'abord.
    public static func visibles(_ l: [PlanApurement]) -> [PlanApurement] {
        l.filter { $0.statut != "refuse" && $0.statut != "termine" }.sorted { a, b in a.numero != b.numero ? a.numero > b.numero : a.id < b.id }
    }

    public static func nbValide(_ texte: String) -> Int? {
        guard let n = Int(texte.trimmingCharacters(in: .whitespaces)), (mensualitesMin...mensualitesMax).contains(n) else { return nil }
        return n
    }

    /// `AAAA-MM-JJ` réel (jour existant), sinon `nil` ; le serveur juge le délai.
    public static func jourValide(_ texte: String) -> String? {
        let t = texte.trimmingCharacters(in: .whitespaces)
        let p = t.split(separator: "-", omittingEmptySubsequences: false)
        guard p.count == 3, p[0].count == 4, p[1].count == 2, p[2].count == 2,
              let a = Int(p[0]), let m = Int(p[1]), let j = Int(p[2]), (1...12).contains(m) else { return nil }
        let bissextile = a % 4 == 0 && (a % 100 != 0 || a % 400 == 0)
        let jours = [31, bissextile ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][m - 1]
        return (1...jours).contains(j) ? t : nil
    }

    public static func saisie(foyerId: String?, nb: String, premiere: String) -> DemandePlanSaisie? {
        guard let f = foyerId, !f.isEmpty, let n = nbValide(nb), let j = jourValide(premiere) else { return nil }
        return DemandePlanSaisie(foyerId: f, nbEcheances: n, premiereEcheance: j)
    }

    public static func intention(_ verbe: String, _ cle: String) -> String { "plan-paiement-\(verbe):\(cle)" }
}
