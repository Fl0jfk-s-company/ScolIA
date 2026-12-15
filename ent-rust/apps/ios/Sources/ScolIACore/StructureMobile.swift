import Foundation

// Structure sur mobile (socle 5), miroir de `StructureMobile.kt`. Sources : `ent-types/src/referentiel.rs`
// (`EnseignementDto`) et `ent-db/src/referentiel_structure.rs` (`JourCalendrier`) ; routes `GET /referentiel/mes-enseignements`
// et `GET /referentiel/calendrier` (déjà versées). Lecture seule : aucune gestion de structure sur mobile (D-003).

public struct Enseignement: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { serviceId }
    public let serviceId: String
    /// `classe` ou `groupe`.
    public let nature: String
    public let cibleCode: String
    public let classeCode: String
    public let matiereLibelle: String
    public let effectif: Int
    public let professeurPrincipal: Bool
    public let libelle: String

    enum CodingKeys: String, CodingKey { case serviceId, nature, cibleCode, classeCode, matiereLibelle, effectif, professeurPrincipal, libelle }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        serviceId = try c.decode(String.self, forKey: .serviceId)
        nature = try c.decode(String.self, forKey: .nature)
        cibleCode = try c.decode(String.self, forKey: .cibleCode)
        classeCode = try c.decodeIfPresent(String.self, forKey: .classeCode) ?? ""
        matiereLibelle = try c.decodeIfPresent(String.self, forKey: .matiereLibelle) ?? ""
        effectif = try c.decodeIfPresent(Int.self, forKey: .effectif) ?? 0
        professeurPrincipal = try c.decodeIfPresent(Bool.self, forKey: .professeurPrincipal) ?? false
        libelle = try c.decodeIfPresent(String.self, forKey: .libelle) ?? ""
    }
}

/// Un jour neutralisé : `vacances`, `ferie`, `ferme`, `banalise` ou `fermeture`.
public struct JourCalendrier: Decodable, Equatable, Sendable {
    public let jour: String
    public let kind: String
    public let libelle: String
    public init(jour: String, kind: String, libelle: String) { self.jour = jour; self.kind = kind; self.libelle = libelle }
}

/// Plusieurs jours consécutifs de même nature et de même libellé.
public struct PeriodeFermee: Equatable, Hashable, Sendable {
    public let du: String
    public let au: String
    public let kind: String
    public let libelle: String
}

public extension ApiClient {
    func mesEnseignements(_ jour: String) async throws -> [Enseignement] { try await get("/referentiel/mes-enseignements?jour=\(q(jour))") }

    func calendrierEtablissement(du: String, au: String) async throws -> [JourCalendrier] {
        try await get("/referentiel/calendrier?du=\(q(du))&au=\(q(au))")
    }
}

public enum StructureMobile {
    /// Fenêtre du calendrier affichée : 120 jours (le serveur accepte jusqu'à 800).
    public static let horizonJours = 120

    public static func libelleKind(_ kind: String) -> String {
        switch kind {
        case "vacances": return "Vacances"
        case "ferie": return "Jour férié"
        case "ferme": return "Établissement fermé"
        case "fermeture": return "Fermeture"
        case "banalise": return "Journée banalisée"
        default: return kind
        }
    }

    public static func libelleNature(_ e: Enseignement) -> String { e.nature == "groupe" ? "Groupe" : "Classe entière" }

    /// Libellé du serveur, sinon reconstruit : « Allemand · 4B-ALL (groupe) ».
    public static func titre(_ e: Enseignement) -> String {
        if !e.libelle.isEmpty { return e.libelle }
        return "\(e.matiereLibelle.isEmpty ? "—" : e.matiereLibelle) · \(e.cibleCode)" + (e.nature == "groupe" ? " (groupe)" : "")
    }

    public static func detail(_ e: Enseignement) -> String {
        [libelleNature(e), e.effectif == 1 ? "1 élève" : "\(e.effectif) élèves", e.professeurPrincipal ? "professeur principal" : nil]
            .compactMap { $0 }.joined(separator: " — ")
    }

    private static let calendrier: Calendar = {
        var c = Calendar(identifier: .gregorian)
        c.timeZone = TimeZone(identifier: "UTC")!
        return c
    }()

    private static let format: DateFormatter = {
        let f = DateFormatter()
        f.calendar = calendrier
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "UTC")
        f.dateFormat = "yyyy-MM-dd"
        return f
    }()

    /// Regroupe les jours consécutifs de même nature et libellé ; un jour mal formé est ignoré.
    public static func periodes(_ jours: [JourCalendrier]) -> [PeriodeFermee] {
        let tries: [(Date, JourCalendrier)] = jours.compactMap { j in format.date(from: String(j.jour.prefix(10))).map { ($0, j) } }
            .sorted { ($0.1.kind, $0.1.libelle, $0.0) < ($1.1.kind, $1.1.libelle, $1.0) }
        var out: [(Date, Date, JourCalendrier)] = []
        for (d, j) in tries {
            if let l = out.last, l.2.kind == j.kind, l.2.libelle == j.libelle,
               let lendemain = calendrier.date(byAdding: .day, value: 1, to: l.1), lendemain >= d {
                out[out.count - 1] = (l.0, max(l.1, d), l.2)
            } else {
                out.append((d, d, j))
            }
        }
        return out.sorted { $0.0 < $1.0 }.map { PeriodeFermee(du: format.string(from: $0.0), au: format.string(from: $0.1), kind: $0.2.kind, libelle: $0.2.libelle) }
    }

    /// « 20/12/2026 » ou « du 20/12/2026 au 03/01/2027 ».
    public static func quand(_ p: PeriodeFermee, dateFr: (String) -> String) -> String {
        p.du == p.au ? dateFr(p.du) : "du \(dateFr(p.du)) au \(dateFr(p.au))"
    }
}
