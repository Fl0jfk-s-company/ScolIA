import Foundation

// Emploi du temps (socle 10) : ma semaine, demain, demandes des professeurs. Miroir de `EdtMobile.kt`.
// Sources : `ent-api/src/edt_s2.rs` (`/edt/semaine`), `ent-types/src/edt_t4.rs` (`/edt/demain`), `ent-api/src/edt_t13.rs`
// (`/edt/demandes`). Le serveur décide de tout : l'appli affiche et gère le 403.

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
}

public struct JourFerme: Decodable, Equatable, Sendable {
    public let jour: String
    public let libelle: String
}

public struct SemaineEdt: Decodable, Equatable, Sendable {
    public let lundi: String
    public let semaineAb: String?
    public let joursFermes: [JourFerme]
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

public struct EdtDemande: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    /// `deplacement`, `echange`, `salle`, `rattrapage`.
    public let nature: String
    public let demandeurUserId: String
    public let nouveauJour: String?
    public let heureDebut: String?
    public let heureFin: String?
    public let collegueUserId: String?
    public let raison: String?
    /// `en_attente_collegue`, `en_attente_adjoint`, `acceptee`, `refusee`, `annulee`.
    public let etat: String
    public let decisionMotif: String?
    public let auto: Bool
    /// Professeur et séance du demandeur, puis du collègue (échange), et salle voulue, en clair.
    public let seanceTexte: String?
    public let contreTexte: String?
    public let salleTexte: String?
}

public struct ConflitDemande: Decodable, Equatable, Sendable {
    public let code: String
}

public struct ResultatDemandeEdt: Decodable, Equatable, Sendable {
    public let demande: EdtDemande
    public let appliquee: Bool
    public let conflits: [ConflitDemande]
}

private struct ReponseEchangeBody: Encodable { let accepte: Bool }
private struct DecisionDemandeBody: Encodable { let accepte: Bool; let motif: String? }

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur valide.
public enum EdtMobile {
    public static let droitDemain = "edt.demain_lire"
    public static let droitFaire = "edt.demande_faire"
    public static let droitTraiter = "edt.demande_traiter"
    public static let maxMotif = 300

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
        let fermes = s.joursFermes.map(\.jour).filter { $0 >= s.lundi && $0 <= fin }
        return Set(s.seances.map(\.jour) + fermes).sorted()
    }

    public static func seancesDu(_ s: SemaineEdt, _ jour: String) -> [SeanceSemaine] {
        s.seances.filter { $0.jour == jour }.sorted { $0.heureDebut < $1.heureDebut }
    }

    /// La séance ne se tient pas à cette place.
    public static func sansCours(_ s: SeanceSemaine) -> Bool { s.statut == "annulee" || s.statut == "deplacee" }

    /// Ce qui a changé, ou `nil`. `changements` : ceux de l'élève, seule source d'un changement de salle.
    public static func changement(_ s: SeanceSemaine, moi: String, changements: [ChangementEdt] = []) -> String? {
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

    // MARK: Demandes

    public static func nature(_ code: String) -> String {
        switch code {
        case "deplacement": return "Déplacement"
        case "echange": return "Échange de séances"
        case "salle": return "Changement de salle"
        case "rattrapage": return "Rattrapage"
        default: return code
        }
    }

    public static func etat(_ d: EdtDemande) -> String {
        switch d.etat {
        case "en_attente_collegue": return "Attend la réponse du collègue"
        case "en_attente_adjoint": return "Attend la décision"
        case "acceptee": return d.auto ? "Acceptée automatiquement" : "Acceptée"
        case "refusee": return "Refusée"
        case "annulee": return "Annulée"
        default: return d.etat
        }
    }

    public static func aRepondre(_ d: EdtDemande, moi: String) -> Bool { d.etat == "en_attente_collegue" && d.collegueUserId == moi }

    public static func annulable(_ d: EdtDemande, moi: String) -> Bool {
        d.demandeurUserId == moi && (d.etat == "en_attente_collegue" || d.etat == "en_attente_adjoint")
    }

    /// Nul ne décide sa propre demande (le serveur le refuse aussi).
    public static func decidable(_ d: EdtDemande, moi: String) -> Bool { d.etat == "en_attente_adjoint" && d.demandeurUserId != moi }

    /// Mes demandes, celles qui attendent ma réponse d'abord (ordre du serveur ensuite).
    public static func trier(_ l: [EdtDemande], moi: String) -> [EdtDemande] {
        l.filter { aRepondre($0, moi: moi) } + l.filter { !aRepondre($0, moi: moi) }
    }

    public static func origine(_ d: EdtDemande, moi: String) -> String {
        d.demandeurUserId == moi ? "Votre demande" : "Un collègue vous propose un échange"
    }

    public static func detail(_ d: EdtDemande) -> String {
        var l: [String] = []
        if let s = d.seanceTexte { l.append((d.nature == "echange" ? "Séance cédée : " : "Séance : ") + s) }
        if let c = d.contreTexte { l.append("Contre : \(c)") }
        if let s = d.salleTexte { l.append("Salle demandée : \(s)") }
        if let j = d.nouveauJour { l.append("Pour le \(AgendaMobile.titreJour(j))") }
        if let h = d.heureDebut { l.append(String(h.prefix(5)) + (d.heureFin.map { "–" + $0.prefix(5) } ?? "")) }
        if let r = d.raison, !r.isEmpty { l.append(r) }
        if let m = d.decisionMotif, !m.isEmpty { l.append("Motif : \(m)") }
        return l.joined(separator: " · ")
    }

    /// Un refus exige un motif.
    public static func decisionValide(accepte: Bool, motif: String) -> Bool {
        let m = motif.trimmingCharacters(in: .whitespacesAndNewlines)
        return m.count <= maxMotif && (accepte || !m.isEmpty)
    }

    /// Message après une décision : une acceptation bloquée par des conflits laisse la demande en attente.
    public static func messageDecision(_ r: ResultatDemandeEdt) -> String {
        if !r.conflits.isEmpty {
            return "Rien n'a été appliqué : conflit d'emploi du temps (\(r.conflits.map(\.code).joined(separator: ", "))). La demande reste en attente."
        }
        if r.appliquee { return "Demande acceptée et appliquée à l'emploi du temps." }
        return r.demande.etat == "refusee" ? "Demande refusée." : "Décision enregistrée."
    }
}

public extension Module {
    static let edtDemain = Module(id: "edtDemain", titre: "Demain", ordre: 81, symbole: "calendar")
    static let edtDemandes = Module(id: "edtDemandes", titre: "Demandes d'emploi du temps", ordre: 82, symbole: "arrow.left.arrow.right")
}

public extension EdtMobile {
    static let declarationDemain = DeclarationModule(.edtDemain) { c in c.profil == .personnel && c.a(EdtMobile.droitDemain) }
    static let declarationDemandes = DeclarationModule(.edtDemandes) { c in
        c.profil == .personnel && (c.a(EdtMobile.droitFaire) || c.a(EdtMobile.droitTraiter))
    }
}

public extension ApiClient {
    func edtDemain() async throws -> TableauDemain { try await get("/edt/demain") }
    func demandesEdt() async throws -> [EdtDemande] { try await get("/edt/demandes") }
    func fileDemandesEdt() async throws -> [EdtDemande] { try await get("/edt/demandes/file") }

    func annulerDemandeEdt(_ id: String, cle: String? = nil) async throws -> EdtDemande {
        try decoder(try await envoyer("POST", "/edt/demandes/\(seg(id))/annuler", corps: Data("{}".utf8), cle: cle))
    }

    func repondreEchangeEdt(_ id: String, accepte: Bool, cle: String? = nil) async throws -> EdtDemande {
        let corps = try Self.encodeur.encode(ReponseEchangeBody(accepte: accepte))
        return try decoder(try await envoyer("POST", "/edt/demandes/\(seg(id))/echange", corps: corps, cle: cle))
    }

    func deciderDemandeEdt(_ id: String, accepte: Bool, motif: String? = nil, cle: String? = nil) async throws -> ResultatDemandeEdt {
        let m = motif?.trimmingCharacters(in: .whitespacesAndNewlines)
        let corps = try Self.encodeur.encode(DecisionDemandeBody(accepte: accepte, motif: (m?.isEmpty ?? true) ? nil : m))
        return try decoder(try await envoyer("POST", "/edt/demandes/\(seg(id))/decision", corps: corps, cle: cle))
    }
}
