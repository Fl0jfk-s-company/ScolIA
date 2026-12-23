import Foundation

// Mon BTS (socle 51, lot PBA3-b), miroir de `Bts.kt`. Source : `ent-api/src/postbac_bts.rs` (`GET /postbac/bts/moi`,
// `GET /postbac/bts/attestations/{id}/pdf`). Épreuves et modes, dates de CCF à venir (jamais les notes avant le jury), crédits,
// notes conservées, stages, attestations. Lecture seule, aucun cache hors ligne ; le serveur juge tout.

public struct ModeMonBts: Decodable, Equatable, Sendable {
    public let epreuveCode: String
    public let libelle: String
    public let coefficientCentiemes: Int
    public let mode: String?
}

public struct CcfMonBts: Decodable, Equatable, Sendable {
    public let libelle: String
    public let prevueLe: String
}

public struct CreditMonBts: Decodable, Equatable, Sendable {
    public let uniteCode: String
    public let libelle: String
    public let credits: Int
    public let acquis: Bool
}

public struct BeneficeMonBts: Decodable, Equatable, Sendable {
    public let epreuveCode: String
    public let noteCentiemes: Int
    public let valableJusquSession: Int
    public let renonceLe: String?
}

public struct AttestationMonBts: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let totalCredits: Int
    public let delivreeLe: String
    public let remplacee: Bool
}

public struct StageMonBts: Decodable, Equatable, Sendable {
    public let libelle: String
    public let du: String
    public let au: String
}

public struct DossierBts: Decodable, Equatable, Identifiable, Sendable {
    public let candidatId: String
    public let eleveNom: String?
    public let specialite: String
    public let session: Int
    public let voie: String
    public let forme: String
    public let modes: [ModeMonBts]
    public let ccfAVenir: [CcfMonBts]
    public let benefices: [BeneficeMonBts]
    public let credits: [CreditMonBts]
    public let totalCredits: Int
    public let attestations: [AttestationMonBts]
    public let stages: [StageMonBts]
    public var id: String { candidatId }
}

/// Logique d'écran pure (testée sans appareil). Aucune règle métier : le serveur décide.
public enum MonBts {
    public static let creditsDiplome = 120

    public static func libelleVoie(_ v: String) -> String {
        switch v {
        case "scolaire": return "Voie scolaire"
        case "apprentissage": return "Apprentissage"
        case "formation_continue": return "Formation continue"
        case "distance": return "Enseignement à distance"
        case "individuel": return "Candidature individuelle"
        default: return v
        }
    }

    public static func libelleMode(_ m: String?) -> String {
        switch m {
        case "ccf": return "Contrôle en cours de formation"
        case "ponctuel": return "Examen ponctuel"
        case "benefice": return "Note conservée"
        case "dispense": return "Dispense"
        case nil: return "Mode à fixer"
        default: return m ?? ""
        }
    }

    /// Centièmes à la française (« 12,50 »).
    public static func centiemes(_ n: Int) -> String { "\(n / 100),\(String(format: "%02d", n % 100))" }

    private static func formateur(_ format: String) -> DateFormatter {
        let f = DateFormatter()
        f.locale = Locale(identifier: "fr_FR")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = format
        return f
    }

    public static func moment(_ iso: String) -> String {
        guard let d = ISO8601DateFormatter().date(from: iso) else { return iso }
        let t = formateur("EEEE d MMMM 'à' HH'h'mm").string(from: d)
        return t.prefix(1).uppercased() + t.dropFirst()
    }

    /// Jour « 3 juin 2027 » d'une date ou d'un instant.
    public static func jour(_ iso: String) -> String {
        let entree = formateur("yyyy-MM-dd")
        guard let d = entree.date(from: String(iso.prefix(10))) else { return iso }
        return formateur("d MMMM yyyy").string(from: d)
    }

    public static func titre(_ d: DossierBts) -> String { (d.eleveNom.map { "\($0) · " } ?? "") + "\(d.specialite) · session \(d.session)" }
    public static func sousTitre(_ d: DossierBts) -> String { "\(libelleVoie(d.voie)), forme \(d.forme)" }
    public static func libelleCredits(_ total: Int) -> String { "Crédits : \(total) / \(creditsDiplome)" }
}

public extension ApiClient {
    /// `GET /postbac/bts/moi`.
    func monBts() async throws -> [DossierBts] { try await get("/postbac/bts/moi") }
    /// PDF d'une attestation, en mémoire seulement ; le serveur juge le droit (404 neutre sinon).
    func attestationBtsPdf(_ id: String) async throws -> Data { try await envoyer("GET", "/postbac/bts/attestations/\(seg(id))/pdf", corps: nil) }
}

// MARK: - Module (registre)

extension Module {
    /// « Mon BTS » (socle 51, PBA3-b) : l'étudiant de BTS (ou le titulaire d'un étudiant mineur) voit ses épreuves, ses crédits et ses attestations.
    public static let monBts = Module(id: "mon_bts", titre: "Mon BTS", ordre: 215, symbole: "graduationcap")
}

extension MonBts {
    /// Visible de l'étudiant et des familles (le serveur ne donne aux titulaires que leurs enfants mineurs) ; le serveur renvoie une liste vide à qui n'est pas candidat.
    public static let declaration = DeclarationModule(.monBts) { $0.profil == .eleve || $0.profil == .famille }
}
