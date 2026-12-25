import Foundation

// Suivi des évaluations : élèves en difficulté d'un cours et évaluations à publier (socle 21, V10 et V11), miroir de
// `SuiviEvaluations.kt`. Lecture seule. Aucun calcul de moyenne ni de seuil ici : le serveur décide des alertes (règles
// déterministes, jamais de score ni de classement, R-V40) et de qui voit quoi (professeur du cours, direction). Réglage des
// seuils, alertes de classe, suites humaines, harmonisation et statistiques : web (D-003). Rien n'est gardé hors ligne.

public struct AlerteEleve: Decodable, Equatable, Sendable {
    public let regle: String
    public let libelle: String
    /// Phrases factuelles écrites par le serveur.
    public let faits: [String]

    public init(regle: String = "", libelle: String, faits: [String] = []) {
        self.regle = regle
        self.libelle = libelle
        self.faits = faits
    }
}

public struct EleveCoursEnAlerte: Decodable, Equatable, Identifiable, Sendable {
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let moyenneCoursM: Int64?
    public let alertes: [AlerteEleve]
    public var id: String { eleveId }

    public init(eleveId: String, nom: String, prenom: String, moyenneCoursM: Int64? = nil, alertes: [AlerteEleve] = []) {
        self.eleveId = eleveId
        self.nom = nom
        self.prenom = prenom
        self.moyenneCoursM = moyenneCoursM
        self.alertes = alertes
    }
}

public struct AlertesCours: Decodable, Equatable, Sendable {
    public let coursId: String
    public let coursLibelle: String
    public let periodeId: String
    public let effectif: Int
    /// Élèves dont la moyenne du cours est sous le seuil.
    public let sousSeuil: Int
    public let eleves: [EleveCoursEnAlerte]
    /// Rappel écrit par le serveur : ces alertes aident à repérer, elles ne décident de rien.
    public let mention: String

    public init(coursId: String, coursLibelle: String, periodeId: String, effectif: Int = 0, sousSeuil: Int = 0, eleves: [EleveCoursEnAlerte] = [], mention: String = "") {
        self.coursId = coursId
        self.coursLibelle = coursLibelle
        self.periodeId = periodeId
        self.effectif = effectif
        self.sousSeuil = sousSeuil
        self.eleves = eleves
        self.mention = mention
    }
}

public struct EvaluationNonPubliee: Decodable, Equatable, Identifiable, Sendable {
    public let evaluationId: String
    public let dateEval: String
    public let jours: Int64
    public let coursId: String
    public let coursLibelle: String
    public let titre: String
    public let resultatsSaisis: Int64
    public let enCoursDeCorrection: Bool
    public let publicationProgrammee: Bool
    public var id: String { evaluationId }

    public init(evaluationId: String, dateEval: String, jours: Int64 = 0, coursId: String, coursLibelle: String, titre: String, resultatsSaisis: Int64 = 0, enCoursDeCorrection: Bool = false, publicationProgrammee: Bool = false) {
        self.evaluationId = evaluationId
        self.dateEval = dateEval
        self.jours = jours
        self.coursId = coursId
        self.coursLibelle = coursLibelle
        self.titre = titre
        self.resultatsSaisis = resultatsSaisis
        self.enCoursDeCorrection = enCoursDeCorrection
        self.publicationProgrammee = publicationProgrammee
    }
}

public struct EvaluationsNonPubliees: Decodable, Equatable, Sendable {
    public let jour: String
    public let delaiJours: Int64
    /// De la plus ancienne à la plus récente.
    public let evaluations: [EvaluationNonPubliee]

    public init(jour: String, delaiJours: Int64 = 0, evaluations: [EvaluationNonPubliee] = []) {
        self.jour = jour
        self.delaiJours = delaiJours
        self.evaluations = evaluations
    }
}

public extension Module {
    static let alertesCours = Module(id: "alertesCours", titre: "Élèves en difficulté", ordre: 330, symbole: "exclamationmark.bubble")
    static let evaluationsNonPubliees = Module(id: "evaluationsNonPubliees", titre: "Évaluations à publier", ordre: 331, symbole: "tray.and.arrow.up")
}

public extension ApiClient {
    func alertesCours(coursId: String, periodeId: String) async throws -> AlertesCours {
        try await get("/eva/v11/cours/\(seg(coursId))/alertes?periode=\(q(periodeId))")
    }

    func evaluationsNonPubliees() async throws -> EvaluationsNonPubliees { try await get("/eva/v10/non-publiees") }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum SuiviEvaluations {
    public static let prefixeChemins = "/eva/"

    /// Un professeur voit les élèves de ses propres cours (le serveur refuse tout autre cours).
    public static let declarationAlertes = DeclarationModule(.alertesCours) { c in
        c.profil == .personnel && c.enseigne
    }

    /// Même droit que le serveur : la direction (verrouillage des périodes, établissement entier).
    public static let declarationNonPubliees = DeclarationModule(.evaluationsNonPubliees) { c in
        c.profil == .personnel && c.aEtablissement("periodes.verrouiller")
    }

    /// Moyenne en millièmes de point → « 12,50 » ; « — » si elle n'existe pas.
    public static func moyenne(_ m: Int64?) -> String {
        guard let m else { return "—" }
        let centiemes = (abs(m) + 5) / 10
        let signe = m < 0 ? "-" : ""
        let reste = centiemes % 100
        return "\(signe)\(centiemes / 100),\(reste < 10 ? "0" : "")\(reste)"
    }

    /// La période qui contient le jour, sinon la dernière commencée, sinon la première.
    public static func periodeParDefaut(_ periodes: [PeriodeEva], jour: String) -> PeriodeEva? {
        if let p = periodes.first(where: { $0.contient(jour) }) { return p }
        if let p = periodes.filter({ $0.dateDebut <= jour }).max(by: { $0.dateDebut < $1.dateDebut }) { return p }
        return periodes.min(by: { $0.dateDebut < $1.dateDebut })
    }

    public static func resume(_ a: AlertesCours) -> String {
        if a.effectif == 0 { return "Aucun élève dans ce cours sur la période." }
        switch a.sousSeuil {
        case 0: return "Aucun élève sous le seuil sur \(a.effectif)."
        case 1: return "1 élève sous le seuil sur \(a.effectif)."
        default: return "\(a.sousSeuil) élèves sous le seuil sur \(a.effectif)."
        }
    }

    /// Élèves à montrer : ceux qui ont au moins une alerte, par nom (jamais classés par moyenne).
    public static func elevesEnAlerte(_ a: AlertesCours) -> [EleveCoursEnAlerte] {
        a.eleves.filter { !$0.alertes.isEmpty }.sorted {
            let n1 = $0.nom.lowercased(), n2 = $1.nom.lowercased()
            return n1 != n2 ? n1 < n2 : $0.prenom.lowercased() < $1.prenom.lowercased()
        }
    }

    public static func nomComplet(_ e: EleveCoursEnAlerte) -> String { "\(e.prenom) \(e.nom)".trimmingCharacters(in: .whitespaces) }

    public static func jour(_ iso: String) -> String {
        iso.count >= 10 ? "\(iso.dropFirst(8).prefix(2))/\(iso.dropFirst(5).prefix(2))/\(iso.prefix(4))" : iso
    }

    public static func retard(_ e: EvaluationNonPubliee) -> String {
        if e.jours <= 0 { return "du jour" }
        if e.jours == 1 { return "depuis 1 jour" }
        return "depuis \(e.jours) jours"
    }

    public static func etat(_ e: EvaluationNonPubliee) -> String {
        if e.publicationProgrammee { return "Publication programmée" }
        if e.enCoursDeCorrection { return "En cours de correction" }
        switch e.resultatsSaisis {
        case 0: return "Aucun résultat saisi"
        case 1: return "1 résultat saisi"
        default: return "\(e.resultatsSaisis) résultats saisis"
        }
    }

    public static func resumeNonPubliees(_ n: EvaluationsNonPubliees) -> String {
        switch n.evaluations.count {
        case 0: return "Aucune évaluation en attente de publication depuis plus de \(n.delaiJours) jours."
        case 1: return "1 évaluation en attente de publication depuis plus de \(n.delaiJours) jours."
        default: return "\(n.evaluations.count) évaluations en attente de publication depuis plus de \(n.delaiJours) jours."
        }
    }
}
