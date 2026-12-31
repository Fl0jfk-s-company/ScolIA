import Foundation

// Emploi du temps (socle 10) : ma semaine et demain. Miroir de `EdtMobile.kt`.
// Sources : `ent-api/src/edt_s2.rs` (`/edt/semaine`), `ent-types/src/edt_t4.rs` (`/edt/demain`). Le serveur décide de tout : l'appli affiche et gère le 403.

public struct SeanceSemaine: Decodable, Equatable, Sendable {
    public let creneauId: String
    public let jour: String
    public let classe: String
    public let matiereLibelle: String
    public let profUserId: String
    public let profNom: String?
    public let remplacantUserId: String?
    public let remplacantNom: String?
    public let salle: String?
    public let heureDebut: String
    public let heureFin: String
    /// `prevue`, `annulee`, `remplacee`, `deplacee` (cours d'origine), `ajoutee` (cours déplacé).
    public let statut: String
    public let deplaceVers: String?
    public let deplaceDepuis: String?
    /// Absence longue du professeur : remplacement en recherche ou remplaçant, jamais le motif.
    public var remplacementEtat: String? = nil
}

public struct JourFerme: Decodable, Equatable, Sendable {
    public let jour: String
    public let libelle: String
}

public struct SemaineEdt: Decodable, Equatable, Sendable {
    public let lundi: String
    public let semaineAb: String?
    public let joursFermes: [JourFerme]
    public let joursStage: [String]?
    public let joursAccueil: [JourFerme]?
    public let seances: [SeanceSemaine]
}

public struct AbsentDemain: Decodable, Equatable, Sendable {
    public let userId: String
    public let nbSeances: Int
    public let nbSansDecision: Int
}

public struct SeanceNonAssureeDemain: Decodable, Equatable, Sendable {
    public let seanceId: String
    public let heureDebut: String
    public let heureFin: String
    public let classe: String
    /// `cours_vacant` ou `non_assuree`.
    public let raison: String
}

public struct SalleFermeeDemain: Decodable, Equatable, Sendable {
    public let salleId: String
    public let nbSeancesADeplacer: Int
}

public struct ChangementsDemain: Decodable, Equatable, Sendable {
    public let annulees: Int
    public let deplacees: Int
    public let neutralisees: Int
    public let modifiees: Int
    public let ajoutees: Int
}

public struct PermanenceDemain: Decodable, Equatable, Sendable {
    public let heureDebut: String
    public let heureFin: String
    public let effectif: Int
}

public struct TableauDemain: Decodable, Equatable, Sendable {
    public let jour: String
    public let intervenantsAbsents: [AbsentDemain]
    public let seancesNonAssurees: [SeanceNonAssureeDemain]
    public let remplacementsFaits: Int
    public let remplacementsAFaire: Int
    public let sallesFermees: [SalleFermeeDemain]
    public let changements: ChangementsDemain
    public let permanences: [PermanenceDemain]
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur valide.
public enum EdtMobile {
    public static let droitDemain = "edt.demain_lire"

    // MARK: Semaine

    static let calendrier: Calendar = {
        var c = Calendar(identifier: .gregorian)
        c.timeZone = TimeZone(identifier: "UTC")!
        return c
    }()

    /// Lundi de la semaine de `jour` (`AAAA-MM-JJ`), décalé de `decalage` semaines ; `jour` tel quel s'il est illisible.
    public static func lundi(_ jour: String, decalage: Int = 0) -> String {
        guard let d = AgendaMobile.date(jour) else { return jour }
        let depuisLundi = (calendrier.component(.weekday, from: d) + 5) % 7
        return ajouter(jour, 7 * decalage - depuisLundi)
    }

    public static func ajouter(_ jour: String, _ jours: Int) -> String {
        guard let d = AgendaMobile.date(jour), let r = calendrier.date(byAdding: .day, value: jours, to: d) else { return jour }
        return AgendaMobile.iso(r)
    }

    /// Sans `eleveId` : sa propre semaine (cible par défaut du serveur).
    public static func cheminSemaine(_ jour: String, eleveId: String? = nil) -> String {
        "/edt/semaine?" + (eleveId.map { "cible=eleve&id=\(seg($0))&" } ?? "") + "jour=\(q(jour))"
    }

    /// Jours à afficher : ceux qui ont des cours ou sont fermés, dans l'ordre.
    public static func jours(_ s: SemaineEdt) -> [String] {
        let fin = ajouter(s.lundi, 6)
        let fermes = (s.joursFermes.map(\.jour) + (s.joursStage ?? []) + (s.joursAccueil ?? []).map(\.jour)).filter { $0 >= s.lundi && $0 <= fin }
        return Set(s.seances.map(\.jour) + fermes).sorted()
    }

    public static func seancesDu(_ s: SemaineEdt, _ jour: String) -> [SeanceSemaine] {
        s.seances.filter { $0.jour == jour }.sorted { $0.heureDebut < $1.heureDebut }
    }

    /// La séance ne se tient pas à cette place.
    public static func sansCours(_ s: SeanceSemaine) -> Bool { s.statut == "annulee" || s.statut == "deplacee" }

    /// Ce qui a changé, ou `nil`. `changements` : ceux de l'élève, seule source d'un changement de salle.
    public static func changement(_ s: SeanceSemaine, moi: String, changements: [ChangementEdt] = []) -> String? {
        let l = [changementDeStatut(s, moi: moi, changements: changements), s.remplacementEtat].compactMap { $0 }
        return l.isEmpty ? nil : l.joined(separator: " · ")
    }

    private static func changementDeStatut(_ s: SeanceSemaine, moi: String, changements: [ChangementEdt]) -> String? {
        switch s.statut {
        case "annulee": return "Annulé"
        case "deplacee": return "Déplacé" + (s.deplaceVers.map { " au \(AgendaMobile.titreJour($0))" } ?? "")
        case "ajoutee": return s.deplaceDepuis.map { "Déplacé depuis le \(AgendaMobile.titreJour($0))" } ?? "Cours ajouté"
        case "remplacee":
            if s.remplacantUserId == moi { return "Vous remplacez" + (s.profNom.map { " \($0)" } ?? "") }
            return "Remplacé" + (s.remplacantNom.map { " par \($0)" } ?? "")
        default:
            guard let c = changements.first(where: {
                $0.nature == "changement_salle" && $0.creneauId == s.creneauId && $0.jour == s.jour
            }) else { return nil }
            return "Salle changée" + (c.nouvelleSalle.map { " : \($0)" } ?? "")
        }
    }

    public static func titreSeance(_ s: SeanceSemaine) -> String {
        "\(s.heureDebut.prefix(5))–\(s.heureFin.prefix(5)) · \(s.matiereLibelle)"
    }

    /// `personnel` : on montre la classe ; élève et famille : le professeur.
    public static func detailSeance(_ s: SeanceSemaine, personnel: Bool) -> String {
        [personnel ? s.classe : s.profNom, s.salle.flatMap { $0.isEmpty ? nil : "salle \($0)" }]
            .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")
    }

    // MARK: Demain

    public static func raisonNonAssuree(_ code: String) -> String { code == "cours_vacant" ? "Poste vacant" : "Non assurée" }

    public static func resumeChangements(_ c: ChangementsDemain) -> String {
        let l = [(c.annulees, "annulée(s)"), (c.deplacees, "déplacée(s)"), (c.neutralisees, "neutralisée(s)"),
                 (c.modifiees, "modifiée(s)"), (c.ajoutees, "ajoutée(s)")]
            .filter { $0.0 > 0 }.map { "\($0.0) \($0.1)" }.joined(separator: ", ")
        return l.isEmpty ? "Aucun changement" : l
    }

}

public extension Module {
    static let edtDemain = Module(id: "edtDemain", titre: "Demain", ordre: 81, symbole: "calendar")
}

public extension EdtMobile {
    static let declarationDemain = DeclarationModule(.edtDemain) { c in c.profil == .personnel && c.a(EdtMobile.droitDemain) }
}

public extension ApiClient {
    func edtDemain() async throws -> TableauDemain { try await get("/edt/demain") }
}
