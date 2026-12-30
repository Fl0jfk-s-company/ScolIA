import Foundation

// Consultations du dossier (socle 27, lot G4-1 ; §11.2, §18.3), miroir de `ConsultationsDossier.kt`. Route `GET /acces/consultations`.
// Fonction et service, jamais le nom ; l'appli ne calcule aucun droit ni exclusion. Jamais en cache hors ligne.

public struct LigneConsultation: Decodable, Equatable, Sendable {
    public let le: String
    public let fonction: String
    public let service: String
    public let nature: String
    public let section: String
    public let motif: String?
    public let mention: String?

    public init(le: String, fonction: String = "", service: String = "", nature: String = "", section: String = "",
                motif: String? = nil, mention: String? = nil) {
        self.le = le; self.fonction = fonction; self.service = service; self.nature = nature
        self.section = section; self.motif = motif; self.mention = mention
    }
}

public struct JourConsultations: Decodable, Equatable, Sendable {
    public let jour: String
    public let lignes: [LigneConsultation]
}

public struct DossierConsulte: Decodable, Equatable, Identifiable, Sendable {
    public let sujetType: String
    public let sujetId: String
    public let libelle: String
    public let total: Int
    public let jours: [JourConsultations]
    public var id: String { sujetType + "/" + sujetId }
}

public struct ConsultationsDossierVue: Decodable, Equatable, Sendable {
    public let depuis: String
    public let dossiers: [DossierConsulte]
}

public extension ApiClient {
    func consultationsDossier() async throws -> ConsultationsDossierVue { try await get("/acces/consultations") }
}

public extension Module {
    static let consultationsDossier = Module(id: "consultationsDossier", titre: "Qui a consulté le dossier", ordre: 225, symbole: "eye")
}

public enum ConsultationsDossier {
    /// Famille et élève (§18.3).
    public static let declaration = DeclarationModule(.consultationsDossier) { $0.profil == .famille || $0.profil == .eleve }

    public static let mention = "L'année scolaire en cours et la précédente. Seules la fonction et le service sont indiqués, jamais le nom."
    public static let aucun = "Aucun dossier à afficher."

    public static func titre(_ d: DossierConsulte) -> String {
        if d.sujetType == "agent" { return "Mon dossier d'agent" }
        let prenom = d.libelle.trimmingCharacters(in: .whitespaces)
        return prenom.isEmpty ? "Dossier de l'élève" : "Dossier de \(prenom)"
    }

    public static func synthese(_ total: Int) -> String {
        switch total {
        case 0: return "Aucune consultation sur la période."
        case 1: return "1 consultation sur la période."
        default: return "\(total) consultations sur la période."
        }
    }

    public static func qui(_ l: LigneConsultation) -> String {
        if let m = l.mention { return m }
        let parties = [l.fonction, l.service].map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        return parties.isEmpty ? "Personnel de l'établissement" : parties.joined(separator: " · ")
    }

    public static func quoi(_ l: LigneConsultation) -> String {
        "\(l.nature) · \(l.section)" + (l.motif.map { " — motif : \($0)" } ?? "")
    }

    /// « 14:05 », heure de Paris ; un instant illisible est rendu vide.
    public static func heure(_ iso: String) -> String { HorlogeParis.format(iso, "HH:mm") ?? "" }
}

/// Instant ISO 8601 (avec ou sans fraction de seconde) rendu à l'heure de Paris.
enum HorlogeParis {
    static func format(_ iso: String, _ motif: String) -> String? {
        let lecteur = ISO8601DateFormatter()
        lecteur.formatOptions = [.withInternetDateTime]
        var date = lecteur.date(from: iso)
        if date == nil {
            lecteur.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
            date = lecteur.date(from: iso)
        }
        guard let d = date else { return nil }
        let f = DateFormatter()
        f.locale = Locale(identifier: "fr_FR")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = motif
        return f.string(from: d)
    }
}
