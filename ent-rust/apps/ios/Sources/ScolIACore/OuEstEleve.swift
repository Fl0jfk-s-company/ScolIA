import Foundation

// « Où est… ? », élèves sans cours et changements de dernière minute (socle 10, lot T4), miroir de `OuEstEleve.kt`.
// Le serveur décide de tout et journalise chaque recherche d'élève. Rien en cache.

public struct Maintenant: Decodable, Equatable, Sendable {
    /// `en_cours`, `pas_de_cours`, `indisponible`.
    public let etat: String
    public let matiere: String?
    public let classe: String?
    public let heureDebut: String?
    public let heureFin: String?

    public init(etat: String, matiere: String? = nil, classe: String? = nil, heureDebut: String? = nil, heureFin: String? = nil) {
        self.etat = etat
        self.matiere = matiere
        self.classe = classe
        self.heureDebut = heureDebut
        self.heureFin = heureFin
    }
}

public struct EleveSansCours: Decodable, Equatable, Sendable {
    public let eleveId: String
    public let eleveNom: String
    public let classe: String?
    public let heureDebut: String
    public let heureFin: String
}

public struct ChangementAConfirmer: Decodable, Equatable, Identifiable, Sendable {
    public let modificationId: String
    public let typeChangement: String
    public let jour: String
    public let heureDebut: String
    public let classe: String
    public let matiereLibelle: String
    public let salle: String?
    public let vuLe: String?
    public var id: String { modificationId }
}

public extension ApiClient {
    func maintenantEleve(_ id: String, usage: String) async throws -> Maintenant {
        try await get("/edt/maintenant/eleves/\(seg(id))?usage=\(seg(usage))")
    }

    func elevesSansCours(_ jour: String) async throws -> [EleveSansCours] {
        try await get("/edt/sans-cours?jour=\(seg(jour))")
    }

    func changementsAConfirmer() async throws -> [ChangementAConfirmer] {
        try await get("/edt/changements-a-confirmer")
    }

    func confirmerChangement(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/edt/changements-a-confirmer/\(seg(id))/vu", corps: Data("{}".utf8), cle: cle)
    }
}

public extension Module {
    static let ouEst = Module(id: "ouEst", titre: "Où est… ?", ordre: 82, symbole: "person.fill.questionmark")
}

public enum OuEstEleve {
    public static let declaration = DeclarationModule(.ouEst) { c in c.profil == .personnel && c.aEtablissement("edt.maintenant_lire") }

    public static let usages = [("recherche", "Recherche"), ("remise", "Remise à un adulte"), ("urgence", "Urgence"), ("infirmerie", "Infirmerie")]
    public static let journal = "Chaque recherche est notée (qui, quel élève, pour quoi)."
    public static let aucunSansCours = "Aucun élève sans cours aujourd'hui."

    public static func phrase(_ m: Maintenant) -> String {
        switch m.etat {
        case "en_cours":
            return "En \(m.matiere ?? "") (\(m.classe ?? "")), de \(DemandesEdt.heureCourte(m.heureDebut ?? "")) à \(DemandesEdt.heureCourte(m.heureFin ?? ""))."
        case "pas_de_cours": return "Pas de cours en ce moment (permanence ou sortie selon son régime)."
        default: return "Information indisponible."
        }
    }

    public struct Plage: Equatable {
        public let titre: String
        public let noms: [String]
    }

    /// Élèves par plage horaire, sans doublon.
    public static func plages(_ l: [EleveSansCours]) -> [Plage] {
        let groupes = Dictionary(grouping: l) { "\($0.heureDebut)|\($0.heureFin)" }
        return groupes.keys.sorted().map { cle in
            let eleves = groupes[cle]!
            let noms = Set(eleves.map { e in [e.eleveNom, e.classe].compactMap { $0 }.joined(separator: " · ") }).sorted()
            let s = noms.count > 1 ? "s" : ""
            return Plage(
                titre: "\(DemandesEdt.heureCourte(eleves[0].heureDebut)) – \(DemandesEdt.heureCourte(eleves[0].heureFin)) (\(noms.count) élève\(s))",
                noms: noms)
        }
    }

    public static func phraseChangement(_ c: ChangementAConfirmer) -> String {
        let quoi: String
        switch c.typeChangement {
        case "intervenant": quoi = "Remplacement à assurer"
        case "changement_lieu": quoi = "Salle changée"
        case "changement_horaire": quoi = "Horaire changé"
        case "deplacement": quoi = "Cours déplacé"
        default: quoi = "Cours ajouté"
        }
        let salle = c.salle.flatMap { $0.isEmpty ? nil : ", salle \($0)" } ?? ""
        return "\(quoi) : \(c.matiereLibelle) \(c.classe), le \(DemandesEdt.dateFr(c.jour)) à \(DemandesEdt.heureCourte(c.heureDebut))\(salle)"
    }
}
