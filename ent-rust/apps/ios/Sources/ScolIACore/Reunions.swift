import Foundation

// MARK: Mes réunions, côté personnel (socle 19, AG7). Miroir de `Reunions.kt`.
// Préparer, convoquer, saisir les présences et rédiger : web. Rien gardé sur le téléphone.

public struct ReunionResume: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let typeReunion: String
    public let titre: String
    public let jour: String
    public let heureDebut: String?
    public let etat: String
}

public struct ListeReunions: Decodable, Equatable, Sendable {
    public let reunions: [ReunionResume]
}

public struct PointReunion: Decodable, Equatable, Sendable {
    public let intitule: String
    public let nature: String
    public let rapporteurNom: String?
    public let dureeMin: Int?
}

public struct ReunionDetail: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let typeReunion: String
    public let titre: String
    public let jour: String
    public let heureDebut: String?
    public let heureFin: String?
    public let lieu: String?
    public let statutEvenement: String
    public let motifAnnulation: String?
    public let organisateurNom: String?
    public let secretaireNom: String?
    public let convoqueeLe: String?
    public let compteRendu: String?
    public let compteRenduDiffuseLe: String?
    public let points: [PointReunion]
    public let jeSuisOrganisateur: Bool
    public let jePeuxEmarger: Bool
    public let maPresence: String?
}

public extension Module {
    static let reunions = Module(id: "reunions", titre: "Mes réunions", ordre: 87, symbole: "person.3")
}

public enum Reunions {
    /// Tout le personnel : le serveur ne liste que les réunions qui le concernent.
    public static let declaration = DeclarationModule(.reunions) { $0.profil == .personnel }

    public static func libelleType(_ t: String) -> String {
        switch t {
        case "equipe": return "Réunion d'équipe"
        case "conseil_pedagogique": return "Conseil pédagogique"
        case "equipe_educative": return "Équipe éducative"
        case "parents": return "Réunion avec les familles"
        case "instance": return "Instance"
        default: return "Autre réunion"
        }
    }

    public static func libelleEtat(_ e: String) -> String {
        switch e {
        case "convoquee": return "Convoquée"
        case "compte_rendu": return "Compte rendu diffusé"
        case "annulee": return "Annulée"
        default: return "En préparation"
        }
    }

    public static func libellePresence(_ p: String) -> String {
        switch p {
        case "present": return "Présent(e)"
        case "retard": return "En retard"
        case "excuse": return "Excusé(e)"
        case "absent": return "Absent(e)"
        default: return "—"
        }
    }

    private static func libelleNature(_ n: String) -> String {
        switch n {
        case "debat": return "Débat"
        case "vote": return "Vote"
        default: return "Information"
        }
    }

    private static func heure(_ h: String) -> String { h.prefix(5).replacingOccurrences(of: ":", with: "h") }

    private static func jourLong(_ iso: String) -> String {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "UTC")
        f.dateFormat = "yyyy-MM-dd"
        guard let d = f.date(from: iso) else { return iso }
        f.locale = Locale(identifier: "fr_FR")
        f.dateFormat = "EEEE d MMMM yyyy"
        return f.string(from: d)
    }

    /// « mardi 12 janvier 2027 · 17h00–18h00 » (heures de l'établissement, telles que reçues).
    public static func quand(_ jour: String, _ debut: String?, _ fin: String? = nil) -> String {
        let h = debut.map { heure($0) + (fin.map { "–" + heure($0) } ?? "") }
        return [jourLong(jour), h].compactMap { $0 }.joined(separator: " · ")
    }

    public static func point(_ p: PointReunion) -> String {
        var t = "\(p.intitule) (\(libelleNature(p.nature)))"
        if let n = p.rapporteurNom { t += ", \(n)" }
        if let m = p.dureeMin { t += ", \(m) min" }
        return t
    }

    /// Convocation reçue ; `nil` pour l'organisateur ou tant qu'elle n'est pas envoyée.
    public static func convocation(_ d: ReunionDetail) -> String? {
        d.jeSuisOrganisateur ? nil : d.convoqueeLe.map { "Convocation reçue le \(MesRendezVous.moment($0))" }
    }

    /// Signature proposée le jour même (jugé par le serveur), tant que la présence n'est pas acquise.
    public static func peutSigner(_ d: ReunionDetail) -> Bool {
        d.jePeuxEmarger && !["present", "retard"].contains(d.maPresence ?? "")
    }

    /// Le brouillon d'un rédacteur n'est pas montré ici : seulement le compte rendu diffusé.
    public static func compteRenduDiffuse(_ d: ReunionDetail) -> String? {
        d.compteRenduDiffuseLe == nil ? nil : d.compteRendu
    }
}

public extension ApiClient {
    func mesReunions() async throws -> ListeReunions { try await get("/agenda/reunions") }

    func reunion(_ id: String) async throws -> ReunionDetail { try await get("/agenda/reunions/\(seg(id))") }

    func emargerReunion(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/agenda/reunions/\(seg(id))/emarger", corps: nil, cle: cle)
    }
}
