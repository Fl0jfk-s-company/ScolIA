import Foundation

// « Répartition de paiement » (socle 24, F1/F2, famille), miroir de `RepartitionsPaiement.kt` : accepter ou refuser un changement de
// payeur qui attend la réponse du payeur désigné (R-F30). Sources : `ent-types/src/finances_comptes.rs` ; routes
// `GET /finances/famille/designations-a-accepter`, `POST /finances/designations/{groupe}/accepter|refuser`. Le serveur cloisonne
// (ses parts, le nombre des autres payeurs) et juge tout. Jamais gardé hors ligne.

public struct PartPayeur: Decodable, Equatable, Sendable {
    public let libelle: String
    public let partBps: Int
    public let rang: Int
    public init(libelle: String = "", partBps: Int, rang: Int = 0) { self.libelle = libelle; self.partBps = partBps; self.rang = rang }
}

public struct DesignationAAccepter: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { groupeId }
    public let groupeId: String
    public let eleveId: String
    public let elevePrenom: String
    public let categorie: String
    public let dateEffet: String
    public let mesParts: [PartPayeur]
    public let autresPayeurs: Int
}

/// `statut` : `effective` ou `en_attente` (d'autres payeurs doivent encore répondre).
public struct ResultatDesignation: Decodable, Equatable, Sendable {
    public let groupeId: String
    public let statut: String
    public let consequencesProposees: Int
}

public extension Module {
    static let repartitionsPaiement = Module(id: "repartitionsPaiement", titre: "Répartition de paiement", ordre: 148, symbole: "person.2.badge.gearshape")
}

public extension ApiClient {
    func designationsAAccepter() async throws -> [DesignationAAccepter] { try await get("/finances/famille/designations-a-accepter") }

    func accepterDesignation(_ groupe: String, cle: String? = nil) async throws -> ResultatDesignation {
        try decoder(try await envoyer("POST", "/finances/designations/\(seg(groupe))/accepter", corps: Data("{}".utf8), cle: cle))
    }

    func refuserDesignation(_ groupe: String, cle: String? = nil) async throws -> ResultatDesignation {
        try decoder(try await envoyer("POST", "/finances/designations/\(seg(groupe))/refuser", corps: Data("{}".utf8), cle: cle))
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum RepartitionsPaiement {
    /// Les familles : le serveur ne montre que ce qui concerne le payeur connecté.
    public static let declaration = DeclarationModule(.repartitionsPaiement) { $0.profil == .famille }

    public static let aucune = "Aucun changement de payeur n'attend votre réponse."
    public static let mentionWeb = "La demande d'une répartition et le dépôt d'une pièce (jugement, convention) se font sur le web."
    public static let confirmerAccepter = "Vous acceptez de payer la part indiquée. La répartition ne s'applique que lorsque tous les payeurs désignés l'ont acceptée."
    public static let confirmerRefuser = "Vous refusez cette répartition. Rien ne change pour l'instant et le secrétariat est prévenu : il pourra vous demander une pièce (jugement, convention) ou un accord."

    private static let categories = [
        "toutes": "Toutes les catégories", "scolarite": "Scolarité", "restauration": "Restauration", "internat": "Internat",
        "activite": "Activités", "frais": "Frais", "voyages": "Voyages", "fournitures": "Fournitures",
    ]

    public static func libelleCategorie(_ code: String) -> String { categories[code] ?? code.replacingOccurrences(of: "_", with: " ") }

    /// `33,33 %` (virgule française, sans zéro inutile) à partir de points de base.
    public static func pourcentage(_ bps: Int) -> String {
        let entier = bps / 100
        let reste = bps % 100
        if reste == 0 { return "\(entier) %" }
        if reste % 10 == 0 { return "\(entier),\(reste / 10) %" }
        return "\(entier),\(reste < 10 ? "0" : "")\(reste) %"
    }

    public static func phraseAutresPayeurs(_ n: Int) -> String {
        switch n {
        case 0: return "Vous êtes le seul payeur désigné."
        case 1: return "1 autre payeur est désigné dans cette répartition."
        default: return "\(n) autres payeurs sont désignés dans cette répartition."
        }
    }

    /// « 12/10/2026 » à partir de `AAAA-MM-JJ` ; un format inattendu est rendu tel quel.
    public static func dateFr(_ iso: String) -> String {
        let p = iso.split(separator: "-", omittingEmptySubsequences: false)
        return p.count == 3 && p[0].count == 4 ? "\(p[2])/\(p[1])/\(p[0])" : iso
    }

    public static func titre(_ d: DesignationAAccepter) -> String { "\(d.elevePrenom) · \(libelleCategorie(d.categorie)) à partir du \(dateFr(d.dateEffet))" }

    public static func phraseReponse(accepte: Bool, statut: String) -> String {
        if !accepte { return "Répartition refusée : rien ne change, le secrétariat est prévenu." }
        if statut == "effective" { return "Répartition acceptée : tous les payeurs ont répondu, elle s'applique à la date d'effet." }
        return "Répartition acceptée : elle s'appliquera quand les autres payeurs désignés l'auront acceptée."
    }

    /// Les plus proches de leur date d'effet d'abord ; ordre stable.
    public static func trier(_ l: [DesignationAAccepter]) -> [DesignationAAccepter] {
        l.sorted { a, b in
            if a.dateEffet != b.dateEffet { return a.dateEffet < b.dateEffet }
            if a.elevePrenom != b.elevePrenom { return a.elevePrenom < b.elevePrenom }
            return a.groupeId < b.groupeId
        }
    }

    public static func intention(_ verbe: String, _ groupe: String) -> String { "repartition-\(verbe):\(groupe)" }
}
