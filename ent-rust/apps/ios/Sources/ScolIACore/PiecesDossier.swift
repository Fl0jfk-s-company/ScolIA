import Foundation

// Pièces demandées à la famille, hors inscriptions (socle 7, lot D5), miroir de `PiecesDossier.kt`. Le serveur relit le droit
// à chaque appel ; la pièce déposée reste en quarantaine jusqu'à l'analyse antivirus, puis l'établissement la contrôle.

public struct PieceDossier: Decodable, Equatable, Sendable, Identifiable {
    public let demandeId: String
    public let libelle: String
    public let echeance: String?
    public let motif: String
    /// `a_fournir`, `en_analyse`, `a_controler`, `refusee`, `perimee`.
    public let etat: String
    public let refusMotif: String?
    public let conseil: String
    public var id: String { demandeId }
}

/// `prenom` vide : les pièces de la personne connectée elle-même.
public struct PiecesDossierSujet: Decodable, Equatable, Sendable {
    public let prenom: String
    public let lignes: [PieceDossier]
}

/// Logique d'écran pure (testée hors iOS).
public enum PiecesDossier {
    public static let photosMax = 50
    public static let octetsMax = 45 * 1024 * 1024
    public static let messageDeposee = "Pièce envoyée. L'établissement la vérifiera."

    /// On ne dépose que ce qui est attendu : ni en cours d'analyse, ni déjà en attente de contrôle.
    public static func aDeposer(_ p: PieceDossier) -> Bool {
        p.etat == "a_fournir" || p.etat == "refusee" || p.etat == "perimee"
    }

    public static func etat(_ p: PieceDossier) -> String {
        switch p.etat {
        case "a_fournir": return "À fournir"
        case "en_analyse": return "Reçue, analyse en cours"
        case "a_controler": return "Reçue, en attente de vérification"
        case "refusee":
            if let m = p.refusMotif, !m.isEmpty { return "Refusée : \(m)" }
            return "Refusée"
        case "perimee": return "Périmée"
        default: return "En cours"
        }
    }

    /// `2026-09-15` devient « Pour le 15/09/2026 » ; une date illisible n'est pas affichée.
    public static func echeance(_ p: PieceDossier) -> String? {
        guard let morceaux = p.echeance?.split(separator: "-"), morceaux.count == 3 else { return nil }
        return "Pour le \(morceaux[2])/\(morceaux[1])/\(morceaux[0])"
    }

    /// `nil` si rien à envoyer, trop de photos ou trop lourd.
    public static func corps(_ photos: [Data]) -> [String]? {
        guard !photos.isEmpty, photos.count <= photosMax, photos.allSatisfy({ !$0.isEmpty }),
              photos.reduce(0, { $0 + $1.count }) <= octetsMax else { return nil }
        return photos.map { $0.base64EncodedString() }
    }

    /// Un même envoi repris après une coupure garde la même clé d'idempotence.
    public static func intention(_ demandeId: String, _ fichiers: [String]) -> String {
        "piece-demandee:\(demandeId):\(fichiers.hashValue)"
    }
}

public extension ApiClient {
    func mesPiecesDossier() async throws -> [PiecesDossierSujet] {
        try await get("/documents/pieces/mes-demandes")
    }

    func deposerPieceDossier(_ demandeId: String, fichiers: [String], cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/documents/pieces/demandes/\(seg(demandeId))/depot",
                              corps: try Self.encodeur.encode(["fichiers": fichiers]), cle: cle)
    }
}
