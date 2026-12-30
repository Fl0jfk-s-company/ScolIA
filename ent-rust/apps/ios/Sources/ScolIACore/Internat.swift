import Foundation

// Internat, côté famille (annoncer une absence) et côté surveillant (attendu de la nuit), socle 41, miroir de `Internat.kt`.
// Sources : `ent-types/src/internat_sorties.rs` (`AbsenceAnnonceDto`, `AbsenceDto`), `ent-types/src/internat_nuit.rs`
// (`AttenduDto`), routes `GET /internat/eleves/{id}/absences`, `POST /internat/absences`, `GET /internat/nuits/{nuit}/attendu`.
// Le serveur juge (lien parent-enfant, heure limite, titulaire, périmètre du surveillant) ; l'appli ne calcule aucune
// règle. Un élève protégé n'est jamais nommé. Rien en cache hors ligne.

/// Une absence d'internat vue par la famille.
public struct AbsenceInternat: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let duNuit: String
    public let auNuit: String
    public let mode: String?
    public let statut: String
    public let tardive: Bool?
    public let motifRefusTexte: String?
    public let opposition: Bool?
    public init(id: String, duNuit: String, auNuit: String, mode: String? = "annonce", statut: String, tardive: Bool? = false, motifRefusTexte: String? = nil, opposition: Bool? = false) {
        self.id = id; self.duNuit = duNuit; self.auNuit = auNuit; self.mode = mode; self.statut = statut
        self.tardive = tardive; self.motifRefusTexte = motifRefusTexte; self.opposition = opposition
    }
}

/// Corps de `POST /internat/absences` : annonce avant l'heure limite (jamais une régularisation depuis l'appli).
public struct AnnonceAbsenceInternat: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let duNuit: String
    public let auNuit: String
    public let regularisation: Bool
    public init(eleveId: String, duNuit: String, auNuit: String, regularisation: Bool = false) {
        self.eleveId = eleveId; self.duNuit = duNuit; self.auNuit = auNuit; self.regularisation = regularisation
    }
}

/// Une ligne de l'attendu d'une nuit. `nom` et `prenom` absents pour un élève protégé caché au lecteur.
public struct LigneAttendu: Decodable, Equatable, Sendable, Identifiable {
    public let eleveId: String
    public let nom: String?
    public let prenom: String?
    public let protege: Bool?
    public let chambreCode: String?
    public let litNumero: Int?
    public let statut: String
    public let motifCode: String?
    public var id: String { eleveId }
    public init(eleveId: String, nom: String? = nil, prenom: String? = nil, protege: Bool? = false, chambreCode: String? = nil, litNumero: Int? = nil, statut: String, motifCode: String? = nil) {
        self.eleveId = eleveId; self.nom = nom; self.prenom = prenom; self.protege = protege
        self.chambreCode = chambreCode; self.litNumero = litNumero; self.statut = statut; self.motifCode = motifCode
    }
}

public struct AttenduNuit: Decodable, Equatable, Sendable {
    public let nuit: String
    public let calculeLe: String?
    public let lignes: [LigneAttendu]
}

/// Logique d'écran pure (testée hors iOS).
public enum Internat {
    public static let prefixeChemins = "/internat/"

    public static let mentionWeb = "Les sorties, les accords, les correspondants et les vœux de cohabitation se gèrent sur le web."

    /// Annonce en deux gestes : on choisit le départ et le nombre de nuits, puis on confirme.
    public static let departs: [(decalage: Int, libelle: String)] = [(0, "Cette nuit"), (1, "Demain soir"), (2, "Après-demain")]
    public static let durees: [(nuits: Int, libelle: String)] = [(1, "1 nuit"), (2, "2 nuits"), (3, "3 nuits")]

    private static func calendrier() -> Calendar {
        var c = Calendar(identifier: .gregorian)
        c.timeZone = TimeZone(identifier: "Europe/Paris") ?? .current
        return c
    }

    /// `2026-06-05` pour une date (heure de Paris).
    public static func jourIso(_ d: Date) -> String {
        let c = calendrier().dateComponents([.year, .month, .day], from: d)
        return String(format: "%04d-%02d-%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0)
    }

    /// Première et dernière nuit : `aujourdhui` + `decalage` jours, sur `nuits` nuits (au moins une).
    public static func plageNuits(aujourdhui: Date, decalage: Int, nuits: Int) -> (du: String, au: String) {
        let cal = calendrier()
        let du = cal.date(byAdding: .day, value: max(decalage, 0), to: aujourdhui) ?? aujourdhui
        let au = cal.date(byAdding: .day, value: max(nuits, 1) - 1, to: du) ?? du
        return (jourIso(du), jourIso(au))
    }

    /// `2026-06-05` → `05/06/2026`.
    public static func date(_ iso: String) -> String {
        let d = iso.prefix(10).split(separator: "-")
        return d.count == 3 ? "\(d[2])/\(d[1])/\(d[0])" : iso
    }

    /// « La nuit du 05/06/2026 » ou « Du 05/06/2026 au 07/06/2026 ».
    public static func periode(_ du: String, _ au: String) -> String {
        du == au ? "La nuit du \(date(du))" : "Du \(date(du)) au \(date(au))"
    }

    public static func libelleStatutAbsence(_ s: String) -> String {
        switch s {
        case "demandee": return "Demandée : en attente de la vie scolaire"
        case "annoncee": return "Annoncée"
        case "acceptee": return "Acceptée"
        case "refusee": return "Refusée"
        case "bloquee": return "Bloquée"
        case "regularisee": return "Régularisée"
        case "annulee": return "Annulée"
        default: return s
        }
    }

    /// Lignes complémentaires : retard d'annonce, opposition (jamais l'identité), motif d'un refus.
    public static func complements(_ a: AbsenceInternat) -> [String] {
        var r: [String] = []
        if a.tardive == true { r.append("Annonce tardive : la vie scolaire décide.") }
        if a.opposition == true { r.append("Un titulaire s'oppose : à régler avec l'établissement.") }
        if let m = a.motifRefusTexte?.trimmingCharacters(in: .whitespacesAndNewlines), !m.isEmpty { r.append("Motif : \(m)") }
        return r
    }

    public static func active(_ a: AbsenceInternat) -> Bool { ["demandee", "annoncee", "acceptee"].contains(a.statut) }

    /// Les plus récentes d'abord ; à égalité, par identifiant (ordre stable).
    public static func ordonner(_ l: [AbsenceInternat]) -> [AbsenceInternat] {
        l.sorted { a, b in a.duNuit != b.duNuit ? a.duNuit > b.duNuit : a.id < b.id }
    }

    public static func nomEleve(_ l: LigneAttendu) -> String {
        if l.protege == true { return "Élève protégé" }
        let n = [l.prenom, l.nom].compactMap { $0 }.joined(separator: " ")
        return n.trimmingCharacters(in: .whitespaces).isEmpty ? "Élève" : n
    }

    public static func libelleStatutAttendu(_ s: String) -> String {
        switch s {
        case "attendu": return "Attendu"
        case "ajoute": return "Nuit exceptionnelle"
        case "retire": return "Retiré de l'attendu"
        case "non_attendu": return "Hors rythme"
        default: return s
        }
    }

    /// Chambre et lit : « Chambre 12 · lit 2 » ; « Sans chambre » sinon.
    public static func emplacement(_ l: LigneAttendu) -> String {
        guard let c = l.chambreCode?.trimmingCharacters(in: .whitespaces), !c.isEmpty else { return "Sans chambre" }
        return "Chambre \(c)" + (l.litNumero.map { " · lit \($0)" } ?? "")
    }

    /// Par chambre puis lit puis nom (ordre stable).
    public static func ordonnerAttendu(_ l: [LigneAttendu]) -> [LigneAttendu] {
        l.sorted { a, b in
            let ca = a.chambreCode ?? "~", cb = b.chambreCode ?? "~"
            if ca != cb { return ca < cb }
            let la = a.litNumero ?? Int.max, lb = b.litNumero ?? Int.max
            if la != lb { return la < lb }
            let na = nomEleve(a), nb = nomEleve(b)
            if na != nb { return na < nb }
            return a.eleveId < b.eleveId
        }
    }

    /// « 18 élèves attendus, 1 retiré » ; les lignes hors rythme ne comptent pas.
    public static func resume(_ l: [LigneAttendu]) -> String {
        let attendus = l.filter { $0.statut == "attendu" || $0.statut == "ajoute" }.count
        let retires = l.filter { $0.statut == "retire" }.count
        let base = attendus == 1 ? "1 élève attendu" : "\(attendus) élèves attendus"
        return retires > 0 ? "\(base), \(retires) retiré" + (retires > 1 ? "s" : "") : base
    }

    /// Même enfant, mêmes nuits : même clé tant que l'issue est incertaine (aucune annonce en double).
    public static func intention(_ c: AnnonceAbsenceInternat) -> String { "internat-absence:\(c.eleveId):\(c.duNuit):\(c.auNuit)" }
}

/// Alerte envoyée à l'astreinte de nuit (INT-251) : `moi` = elle m'est adressée.
public struct AlerteNuit: Decodable, Identifiable, Hashable, Sendable {
    public let sourceId: String
    public let genre: String
    public let accuseeLe: String?
    public let moi: Bool?
    public var id: String { sourceId }
    public var aAccuser: Bool { moi == true && accuseeLe == nil }
}

public extension ApiClient {
    func alertesNuit() async throws -> [AlerteNuit] { try await get("/internat/encadrement/astreinte/alertes") }

    func accuserAlerteNuit(_ sourceId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/internat/encadrement/astreinte/alertes/\(seg(sourceId))/accuser", corps: nil, cle: cle)
    }

    func planningInternat(_ eleveId: String) async throws -> PlanningInternat { try await get("/internat/eleves/\(seg(eleveId))/planning") }

    /// `GET /internat/eleves/{id}/absences` : absences d'internat de l'enfant (lien parent-enfant jugé par le serveur).
    func absencesInternat(_ eleveId: String) async throws -> [AbsenceInternat] { try await get("/internat/eleves/\(seg(eleveId))/absences") }
    /// `POST /internat/absences` : annonce une absence ; `cle` rejouée par l'appelant en cas de doute.
    func annoncerAbsenceInternat(_ corps: AnnonceAbsenceInternat, cle: String? = nil) async throws -> AbsenceInternat {
        try decoder(try await envoyer("POST", "/internat/absences", corps: try Self.encodeur.encode(corps), cle: cle))
    }
    /// `GET /internat/nuits/{nuit}/attendu` : l'attendu d'une nuit pour le périmètre du surveillant.
    func attenduNuit(_ nuit: String) async throws -> AttenduNuit { try await get("/internat/nuits/\(seg(nuit))/attendu") }
}

// MARK: - Modules (registre)

extension Module {
    /// Internat de mon enfant (socle 41) : annoncer une absence, suivre les demandes. Famille.
    public static let internatFamille = Module(id: "internatFamille", titre: "Internat de mon enfant", ordre: 208, symbole: "bed.double")
    /// Nuit à l'internat (socle 41) : qui est attendu, où. Personnel de l'internat.
    public static let internatNuit = Module(id: "internatNuit", titre: "Internat : la nuit", ordre: 209, symbole: "moon.stars")
}

extension DeclarationModule {
    public static let internatFamille = DeclarationModule(.internatFamille) { $0.profil == .famille }
    public static let internatNuit = DeclarationModule(.internatNuit) { $0.profil == .personnel && $0.a("internat.lire") }
}

/// Un temps du soir prévu pour un interne (étude, activité).
public struct TempsInternat: Decodable, Equatable, Sendable {
    public let libelle: String
    public let lieu: String?
    public let debut: String
    public let fin: String
}

public struct PlanningInternat: Decodable, Equatable, Sendable {
    public let etudesEtActivites: [TempsInternat]
}

/// « mar. 7 déc. à 17 h 30 », à l'heure de Paris.
public func libelleTempsInternat(_ debut: String) -> String {
    let iso = ISO8601DateFormatter()
    guard let d = iso.date(from: debut) else { return debut }
    let f = DateFormatter()
    f.locale = Locale(identifier: "fr_FR")
    f.timeZone = TimeZone(identifier: "Europe/Paris")
    f.dateFormat = "EEE d MMM 'à' HH'h'mm"
    return f.string(from: d)
}
