import Foundation

// MARK: Discipline (socle 13, lot D11) : faits concernant l'enfant, vus par la famille
// Miroir de `FaitsFamille.kt`. Le serveur ne rend un fait qu'une fois qu'un texte a été rédigé pour la famille, et seulement la
// part de **son** enfant : jamais le texte interne, jamais un autre élève. Libellés déjà en mots simples. Lecture seule.

public struct FaitFamille: Codable, Equatable, Identifiable, Sendable {
    public let incidentId: String
    public let survenuLe: String
    public let lieu: String
    public let categories: [String]
    /// « mis en cause », « victime » ou « concerné ».
    public let place: String
    public let texte: String?
    public let suite: String?
    /// « En cours de traitement » ou « Traité ».
    public let etat: String
    public var id: String { incidentId }

    public init(incidentId: String, survenuLe: String, lieu: String = "", categories: [String] = [], place: String = "", texte: String? = nil, suite: String? = nil, etat: String = "") {
        self.incidentId = incidentId; self.survenuLe = survenuLe; self.lieu = lieu; self.categories = categories
        self.place = place; self.texte = texte; self.suite = suite; self.etat = etat
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        incidentId = try c.decode(String.self, forKey: .incidentId)
        survenuLe = try c.decode(String.self, forKey: .survenuLe)
        lieu = try c.decodeIfPresent(String.self, forKey: .lieu) ?? ""
        categories = try c.decodeIfPresent([String].self, forKey: .categories) ?? []
        place = try c.decodeIfPresent(String.self, forKey: .place) ?? ""
        texte = try c.decodeIfPresent(String.self, forKey: .texte)
        suite = try c.decodeIfPresent(String.self, forKey: .suite)
        etat = try c.decodeIfPresent(String.self, forKey: .etat) ?? ""
    }
}

public enum FaitsFamille {
    public static let mention = "Seuls les faits pour lesquels l'établissement a rédigé un texte à votre intention sont affichés."

    private static func instant(_ iso: String) -> Date? {
        let a = ISO8601DateFormatter()
        a.formatOptions = [.withInternetDateTime]
        let b = ISO8601DateFormatter()
        b.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return a.date(from: iso) ?? b.date(from: iso)
    }

    /// Le plus récent d'abord.
    public static func ordonner(_ l: [FaitFamille]) -> [FaitFamille] {
        l.sorted { (instant($0.survenuLe) ?? .distantPast) > (instant($1.survenuLe) ?? .distantPast) }
    }

    public static func titre(_ f: FaitFamille) -> String {
        var jour = f.survenuLe
        if let d = instant(f.survenuLe) {
            let fm = DateFormatter()
            fm.locale = Locale(identifier: "en_US_POSIX")
            fm.timeZone = TimeZone(identifier: "Europe/Paris")
            fm.dateFormat = "dd/MM/yyyy"
            jour = fm.string(from: d)
        }
        return "Fait du \(jour)" + (f.place.isEmpty ? "" : " · \(f.place)")
    }

    public static func detail(_ f: FaitFamille) -> String {
        [f.lieu, f.categories.joined(separator: ", "), f.etat].filter { !$0.isEmpty }.joined(separator: " · ")
    }

    public static func complements(_ f: FaitFamille) -> [String] {
        var l: [String] = []
        if let t = f.texte?.trimmingCharacters(in: .whitespacesAndNewlines), !t.isEmpty { l.append(t) }
        if let s = f.suite?.trimmingCharacters(in: .whitespacesAndNewlines), !s.isEmpty { l.append("Suite : \(s)") }
        return l
    }
}

public extension ApiClient {
    func faitsFamille(_ eleveId: String) async throws -> [FaitFamille] { try await get("/eleves/\(seg(eleveId))/discipline/faits") }
}
