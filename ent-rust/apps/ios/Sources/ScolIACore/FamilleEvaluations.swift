import Foundation

// Évaluations : relevé expliqué, ce qui vient, rattrapages (socle 21, lot V7), miroir de `FamilleEvaluations.kt`.
// Sources : `ent-types/src/evaluations_v7.rs`, `evaluations.rs` (`PeriodeReleveDto`). **Aucun calcul de moyenne ici** :
// moyennes, explications et statistiques viennent du moteur unique du serveur, en millièmes de point ; l'écran ne fait
// que les mettre en forme. Des statistiques, jamais un classement : aucun rang, aucun tri par valeur. Données lues à
// chaque ouverture (une moyenne provisoire ne doit jamais être servie périmée depuis un cache).

public struct PeriodeReleve: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    /// Période de l'année correspondante : celle qu'attend le relevé (V7), pas la période de notes `id`.
    public let periodeAnneeId: String?
    public let code: String?
    public let libelle: String
    public let dateDebut: String
    public let dateFin: String
    public let statut: String?
    public init(id: String, periodeAnneeId: String? = nil, code: String? = nil, libelle: String, dateDebut: String, dateFin: String, statut: String? = nil) {
        self.id = id; self.periodeAnneeId = periodeAnneeId; self.code = code; self.libelle = libelle; self.dateDebut = dateDebut; self.dateFin = dateFin; self.statut = statut
    }
}

public struct StatsFamille: Decodable, Equatable, Sendable {
    public let effectif: Int
    public let moyenneM: Int64
    public let minM: Int64
    public let maxM: Int64
    public let medianeM: Int64?
    public init(effectif: Int, moyenneM: Int64, minM: Int64, maxM: Int64, medianeM: Int64? = nil) {
        self.effectif = effectif; self.moyenneM = moyenneM; self.minM = minM; self.maxM = maxM; self.medianeM = medianeM
    }
}

public struct ResultatReleve: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { evaluationId }
    public let evaluationId: String
    public let titre: String
    public let dateEval: String
    public let statut: String
    public let abreviation: String
    public let valeurM: Int64?
    public let baremeM: Int64
    public let coefM: Int64
    public let commentaire: String?
    public let stats: StatsFamille?
    public let revisionPossible: Bool
    public init(evaluationId: String, titre: String, dateEval: String, statut: String = "", abreviation: String = "",
                valeurM: Int64? = nil, baremeM: Int64, coefM: Int64 = 1000, commentaire: String? = nil,
                stats: StatsFamille? = nil, revisionPossible: Bool = false) {
        self.evaluationId = evaluationId; self.titre = titre; self.dateEval = dateEval; self.statut = statut
        self.abreviation = abreviation; self.valeurM = valeurM; self.baremeM = baremeM; self.coefM = coefM
        self.commentaire = commentaire; self.stats = stats; self.revisionPossible = revisionPossible
    }
}

public struct MatiereReleve: Decodable, Equatable, Sendable {
    public let matiereId: String?
    public let matiereLibelle: String
    public let moyenneM: Int64?
    public let coefM: Int64
    public let horsMoyenneGenerale: Bool
    public let explication: [String]
    public let resultats: [ResultatReleve]
}

public struct EvaluationRetiree: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { evaluationId }
    public let evaluationId: String
    public let titre: String
    public let dateEval: String
    public let matiereLibelle: String
    public let mention: String
}

public struct CalendrierPeriode: Decodable, Equatable, Sendable {
    public let dateDebut: String
    public let dateFin: String
    public let dateArret: String?
    public let dateConseil: String?
}

/// `GET /eva/v7/eleves/{id}/releve?periode_id=`.
public struct ReleveV7: Decodable, Equatable, Sendable {
    public let eleveId: String
    public let periodeId: String
    public let periodeLibelle: String
    public let echelleM: Int64
    public let etatPeriode: String?
    public let provisoire: Bool
    public let mentionProvisoire: String?
    public let calendrier: CalendrierPeriode?
    public let matieres: [MatiereReleve]
    public let moyenneGeneraleM: Int64?
    public let explicationGenerale: [String]
    public let retirees: [EvaluationRetiree]
}

public struct EvaluationAnnoncee: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { evaluationId }
    public let evaluationId: String
    public let titre: String
    public let dateEval: String
    public let matiereLibelle: String
    public let baremeM: Int64?
    public let coefM: Int64
}

public struct RattrapageFamille: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { rattrapageId }
    public let rattrapageId: String
    public let evaluationTitre: String
    public let matiereLibelle: String
    public let nature: String
    public let prevuLe: String
    public let heure: String?
    public let lieu: String?
    public let modalite: String
    public let echeance: String
}

public struct DispenseFamille: Decodable, Equatable, Sendable {
    public let matiereLibelle: String
    public let nature: String
    public let libelle: String
    public let du: String
    public let au: String?
}

/// `GET /eva/v7/eleves/{id}/a-venir`.
public struct AVenir: Decodable, Equatable, Sendable {
    public let eleveId: String
    public let jour: String
    public let evaluations: [EvaluationAnnoncee]
    public let rattrapages: [RattrapageFamille]
    public let dispenses: [DispenseFamille]
    public init(eleveId: String, jour: String, evaluations: [EvaluationAnnoncee] = [], rattrapages: [RattrapageFamille] = [],
                dispenses: [DispenseFamille] = []) {
        self.eleveId = eleveId; self.jour = jour; self.evaluations = evaluations; self.rattrapages = rattrapages; self.dispenses = dispenses
    }
}

/// `GET /eva/v7/glossaire`.
public struct EntreeGlossaire: Decodable, Equatable, Sendable {
    public let categorie: String
    public let terme: String
    public let abreviation: String
    public let definition: String
}

public extension ApiClient {
    /// Périodes du relevé, désignées par la période de l'année ; celles qui n'en ont pas n'ont pas de relevé à demander.
    func periodesReleve() async throws -> [PeriodeReleve] {
        let toutes: [PeriodeReleve] = try await get("/evaluations/periodes")
        return toutes.compactMap { p in
            p.periodeAnneeId.map {
                PeriodeReleve(id: $0, periodeAnneeId: $0, code: p.code, libelle: p.libelle, dateDebut: p.dateDebut, dateFin: p.dateFin, statut: p.statut)
            }
        }
    }

    func releveExplique(_ eleveId: String, periode: String) async throws -> ReleveV7 {
        try await get("/eva/v7/eleves/\(seg(eleveId))/releve?periode_id=\(q(periode))")
    }

    func aVenir(_ eleveId: String) async throws -> AVenir { try await get("/eva/v7/eleves/\(seg(eleveId))/a-venir") }

    func glossaire() async throws -> [EntreeGlossaire] { try await get("/eva/v7/glossaire") }
}

/// Mise en forme pure. Aucune règle métier : le serveur décide de tout.
public extension Module {
    static let releve = Module(id: "releve", titre: "Relevé expliqué", ordre: 187, symbole: "star")
}

public enum FamilleEvaluations {
    /// Relevé expliqué, ce qui vient et rattrapages : l'élève et la famille (le serveur refuse l'enfant sans droit aux notes).
    public static let declaration = DeclarationModule(.releve) { c in c.profil == .eleve || c.profil == .famille }

    /// Chemins de ce lot : aucune lecture ne doit passer par le cache hors ligne.
    public static let prefixesChemins = ["/eva/v7/", "/evaluations/periodes"]

    /// Millièmes de point → « 12,5 » (dixième, virgule française, arrondi au plus proche).
    public static func points(_ m: Int64) -> String {
        let dixiemes = (abs(m) + 50) / 100
        let t = "\(dixiemes / 10),\(dixiemes % 10)"
        return m < 0 && dixiemes != 0 ? "−\(t)" : t
    }

    /// « 14,5 » ou « — » si aucune moyenne.
    public static func moyenne(_ m: Int64?) -> String { m.map(points) ?? "—" }

    /// « 13,0 / 20,0 » pour une note, ou le libellé court du statut (« Abs », « Disp », « NR »…).
    public static func texteResultat(_ r: ResultatReleve) -> String {
        if let v = r.valeurM { return "\(points(v)) / \(points(r.baremeM))" }
        if !r.abreviation.isEmpty { return r.abreviation }
        return "—"
    }

    /// Statistiques d'une évaluation en une phrase ; la médiane n'est dite que si le serveur l'envoie.
    public static func phraseStats(_ s: StatsFamille) -> String {
        let base = "Classe (\(s.effectif) élèves notés) : moyenne \(points(s.moyenneM)), de \(points(s.minM)) à \(points(s.maxM))"
        if let m = s.medianeM { return "\(base), médiane \(points(m))" }
        return base
    }

    public static func libelleNatureRattrapage(_ code: String) -> String {
        switch code {
        case "rattrapage": return "Rattrapage"
        case "remplacement": return "Évaluation de remplacement"
        default: return "À passer"
        }
    }

    public static func libelleCategorieGlossaire(_ code: String) -> String {
        switch code {
        case "statut": return "Statuts d'un résultat"
        case "mention": return "Mentions"
        case "statistique": return "Statistiques"
        default: return "Autres"
        }
    }

    /// `HH:MM:SS` → `HH:MM` ; un format inattendu est rendu tel quel.
    public static func heureCourte(_ h: String) -> String {
        let c = Array(h)
        return c.count >= 5 && c[2] == ":" ? String(c[0..<5]) : h
    }

    /// La période du jour (dates ISO : la comparaison de chaînes suffit), sinon la plus récente.
    public static func periodeParDefaut(_ periodes: [PeriodeReleve], jour: String) -> PeriodeReleve? {
        periodes.first { $0.dateDebut <= jour && jour <= $0.dateFin } ?? periodes.max { $0.dateDebut < $1.dateDebut }
    }

    public static func avenirVide(_ a: AVenir) -> Bool { a.evaluations.isEmpty && a.rattrapages.isEmpty && a.dispenses.isEmpty }
}
