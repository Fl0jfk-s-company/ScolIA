import Foundation

// MARK: Inscriptions aux séances à places, familles et élèves (socle 19, AG6). Miroir de `SeancesPlaces.kt`.
// Préparer, ouvrir, pointer : web. Rien gardé sur le téléphone.

public struct SeanceResume: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let titre: String
    public let statut: String
    public let prochainJour: String?
    public let placesRestantes: Int
}

public struct ListeSeances: Decodable, Equatable, Sendable {
    public let sessions: [SeanceResume]
}

public struct CreneauSeance: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let jour: String
    public let heureDebut: String
    public let heureFin: String
    public let lieu: String?
    public let capacite: Int
    public let prises: Int
    public let annule: Bool
    public let motifAnnulation: String?
    public let passe: Bool
}

public struct EleveSeance: Decodable, Equatable, Sendable {
    public let eleveId: String
    public let nom: String
}

public struct InscriptionSeance: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let creneauId: String
    public let eleveId: String
    public let eleveNom: String
    public let statut: String
    public let accompagnants: Int
}

public struct SeanceDetail: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let titre: String
    public let description: String?
    public let statut: String
    public let limiteLe: String?
    public let accompagnantsMax: Int
    public let motifAnnulation: String?
    public let jePeuxInscrire: Bool
    public let creneaux: [CreneauSeance]
    public let eleves: [EleveSeance]
    public let inscriptions: [InscriptionSeance]
}

public struct DemandeInscriptionSeance: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let accompagnants: Int
    public init(eleveId: String, accompagnants: Int) {
        self.eleveId = eleveId
        self.accompagnants = accompagnants
    }
}

public extension Module {
    static let seancesPlaces = Module(id: "seances_places", titre: "Inscriptions aux séances", ordre: 88, symbole: "person.badge.plus")
}

public enum SeancesPlaces {
    /// Familles et élèves : le serveur ne liste que les séances ouvertes à leurs élèves.
    public static let declaration = DeclarationModule(.seancesPlaces) { $0.profil == .famille || $0.profil == .eleve }

    public static func jour(_ j: String) -> String {
        let lecture = DateFormatter()
        lecture.locale = Locale(identifier: "en_US_POSIX")
        lecture.dateFormat = "yyyy-MM-dd"
        guard let d = lecture.date(from: j) else { return j }
        let f = DateFormatter()
        f.locale = Locale(identifier: "fr_FR")
        f.dateFormat = "EEEE d MMMM yyyy"
        return f.string(from: d)
    }

    private static func heure(_ h: String) -> String { String(h.prefix(5)).replacingOccurrences(of: ":", with: "h") }

    public static func quand(_ c: CreneauSeance) -> String {
        "\(jour(c.jour)) · \(heure(c.heureDebut))–\(heure(c.heureFin))"
    }

    public static func places(_ c: CreneauSeance) -> String {
        switch max(c.capacite - c.prises, 0) {
        case 0: return "Complet (liste d'attente)"
        case 1: return "1 place"
        case let n: return "\(n) places"
        }
    }

    public static func libelleStatut(_ s: String) -> String { s == "attente" ? "Sur liste d'attente" : "Inscrit(e)" }

    public static func peutInscrire(_ d: SeanceDetail, _ c: CreneauSeance, eleveId: String?) -> Bool {
        guard let e = eleveId else { return false }
        return d.jePeuxInscrire && !c.annule && !c.passe && !d.inscriptions.contains { $0.eleveId == e }
    }

    public static func peutDesinscrire(_ d: SeanceDetail, _ i: InscriptionSeance) -> Bool {
        d.creneaux.first { $0.id == i.creneauId }?.passe == false
    }
}

public extension ApiClient {
    func seancesPlaces() async throws -> ListeSeances { try await get("/agenda/sessions") }

    func seancePlaces(_ id: String) async throws -> SeanceDetail { try await get("/agenda/sessions/\(seg(id))") }

    func inscrireSeance(_ creneauId: String, _ corps: DemandeInscriptionSeance, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/agenda/session-creneaux/\(seg(creneauId))/inscrire", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    func desinscrireSeance(_ inscriptionId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/agenda/session-inscriptions/\(seg(inscriptionId))/annuler", corps: nil, cle: cle)
    }
}
