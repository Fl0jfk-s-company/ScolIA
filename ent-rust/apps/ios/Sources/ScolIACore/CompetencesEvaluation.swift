import Foundation

// Compétences d'une évaluation (socle 22, lot C2) : positionner les élèves sur les éléments choisis. Le choix des éléments
// reste sur le web. Sources : `ent-types/src/competences_suivi.rs`. Aucun cache hors ligne (préfixe `/competences/`).

public struct ElementGrille: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let code: String
    public let libelle: String
}

public struct CaseCompetence: Decodable, Equatable, Sendable {
    public let elementId: String
    public let echelleCode: String
    public let statut: String?
    public let niveauCode: String?
}

public struct LigneCompetences: Decodable, Equatable, Identifiable, Sendable {
    public let eleveId: String
    public let nom: String
    public let prenom: String
    /// `absent`, `a_rattraper`, `dispense` ou `non_rendu` à l'évaluation : on ne positionne pas.
    public let empeche: String?
    public let saisieOuverte: Bool
    public let cases: [CaseCompetence]
    public var id: String { eleveId }
}

public struct GrilleCompetences: Decodable, Equatable, Sendable {
    public let evaluationId: String
    public let titre: String
    public let date: String
    public let peutSaisir: Bool
    public let elements: [ElementGrille]
    public let eleves: [LigneCompetences]
}

public struct SaisieCaseCompetence: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let elementId: String
    public var statut: String?
    public var niveau: String?
    public var motif: String?
}

public struct SaisirColonnesBody: Encodable, Equatable, Sendable {
    public let saisies: [SaisieCaseCompetence]
    public init(saisies: [SaisieCaseCompetence]) { self.saisies = saisies }
}

/// Valeur d'une case : `""` vide, `n:<niveau>` positionné, `ne` non évalué, `nv:<motif>` non évaluable, `nv` non évaluable déjà enregistré.
public enum CompetencesEvaluation {
    public static func valeur(_ c: CaseCompetence) -> String {
        switch c.statut {
        case "positionne": return c.niveauCode.map { "n:\($0)" } ?? ""
        case "non_evalue": return "ne"
        // Le motif interne n'est pas rendu par la grille : on n'en affiche donc aucun.
        case "non_evaluable": return "nv"
        default: return ""
        }
    }

    public static func libelleEmpeche(_ m: String) -> String {
        switch m {
        case "absent": return "Absent"
        case "a_rattraper": return "À rattraper"
        case "non_rendu": return "Non rendu"
        default: return "Dispensé"
        }
    }

    /// `actuelle` : valeur enregistrée ; un « non évaluable » enregistré s'affiche sans motif.
    public static func options(_ echelle: EchelleCompetence?, actuelle: String = "") -> [(valeur: String, libelle: String)] {
        var o: [(valeur: String, libelle: String)] = [("", "—")]
        o += (echelle?.niveaux ?? []).sorted { $0.rang < $1.rang }.map { ("n:\($0.code)", $0.libelle) }
        o.append(("ne", "Non évalué"))
        if actuelle == "nv" { o.append(("nv", "Non évaluable")) }
        o += CompetencesPersonnel.motifsNonEvaluable.map { ("nv:\($0)", "Non évaluable : \(CompetencesPersonnel.libelleMotifNonEvaluable($0))") }
        return o
    }

    private static func saisie(_ eleveId: String, _ elementId: String, _ v: String) -> SaisieCaseCompetence {
        var s = SaisieCaseCompetence(eleveId: eleveId, elementId: elementId)
        if v.hasPrefix("n:") { s.statut = "positionne"; s.niveau = String(v.dropFirst(2)) }
        else if v.hasPrefix("nv:") { s.statut = "non_evaluable"; s.motif = String(v.dropFirst(3)) }
        else if v == "ne" { s.statut = "non_evalue" }
        return s
    }

    /// Seules les cases modifiées partent ; la clé de `saisi` est « élève|élément ».
    public static func modifications(_ g: GrilleCompetences, _ saisi: [String: String]) -> [SaisieCaseCompetence] {
        g.eleves.flatMap { l in
            l.cases.compactMap { c -> SaisieCaseCompetence? in
                guard let nouveau = saisi["\(l.eleveId)|\(c.elementId)"], nouveau != valeur(c) else { return nil }
                return saisie(l.eleveId, c.elementId, nouveau)
            }
        }
    }
}

public extension ApiClient {
    func competencesEvaluation(_ evaluationId: String) async throws -> GrilleCompetences {
        try await get("/competences/evaluations/\(seg(evaluationId))")
    }

    func saisirCompetencesEvaluation(_ evaluationId: String, _ corps: SaisirColonnesBody) async throws -> GrilleCompetences {
        try decoder(try await envoyer("POST", "/competences/evaluations/\(seg(evaluationId))/positionnements", corps: try Self.encodeur.encode(corps)))
    }
}
