import Foundation

// Inclusion (socle 35, lot IN10b), miroir d'`InclusionIn10b.kt`. Sources : `ent-db/src/inclusion_in3b.rs` (`EleveAmenage`)
// et `inclusion_in5a.rs` (`MaConvocation`). Santé indirecte : jamais de cache hors ligne (préfixe `/inclusion/`), jamais
// dans les journaux. Aucune route ajoutée (`docs/socles/35_INCLUSION_IN10B_LIVRAISON.md`).

/// `GET /inclusion/mes-eleves-amenages` : un élève de mes classes qui a des mesures en vigueur ; `lu` : j'ai accusé lecture.
public struct EleveAmenage: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { eleveId }
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let classe: String?
    public let mesures: [MesureServie]
    public let lu: Bool

    enum CodingKeys: String, CodingKey { case eleveId, nom, prenom, classe, mesures, lu }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        eleveId = try c.decode(String.self, forKey: .eleveId)
        nom = try c.decode(String.self, forKey: .nom)
        prenom = try c.decode(String.self, forKey: .prenom)
        classe = try c.decodeIfPresent(String.self, forKey: .classe)
        mesures = try c.decodeIfPresent([MesureServie].self, forKey: .mesures) ?? []
        lu = try c.decodeIfPresent(Bool.self, forKey: .lu) ?? false
    }

    public init(eleveId: String, nom: String, prenom: String, classe: String? = nil, mesures: [MesureServie] = [], lu: Bool = false) {
        self.eleveId = eleveId; self.nom = nom; self.prenom = prenom; self.classe = classe; self.mesures = mesures; self.lu = lu
    }
}

/// Décision du relevé codé d'une réunion diffusée (jamais le compte rendu).
public struct DecisionConvocation: Decodable, Equatable, Sendable {
    public let decision: String
    public let mesureCode: String?
    public let mesureLibelle: String?
    public init(decision: String, mesureCode: String? = nil, mesureLibelle: String? = nil) {
        self.decision = decision; self.mesureCode = mesureCode; self.mesureLibelle = mesureLibelle
    }
}

/// Texte générique validé de la convocation dans la langue demandée (aucune donnée d'élève dedans).
public struct ModeleTraduit: Decodable, Equatable, Sendable {
    public let id: String
    public let code: String
    public let langue: String
    public let version: Int
    public let texte: String
    public let valideLe: String

    enum CodingKeys: String, CodingKey { case id, code, langue, version, texte, valideLe }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        code = try c.decode(String.self, forKey: .code)
        langue = try c.decode(String.self, forKey: .langue)
        version = try c.decodeIfPresent(Int.self, forKey: .version) ?? 1
        texte = try c.decode(String.self, forKey: .texte)
        valideLe = try c.decodeIfPresent(String.self, forKey: .valideLe) ?? ""
    }

    public init(id: String, code: String, langue: String, version: Int = 1, texte: String, valideLe: String = "") {
        self.id = id; self.code = code; self.langue = langue; self.version = version; self.texte = texte; self.valideLe = valideLe
    }
}

/// `GET /inclusion/mes-convocations` : `jour` au format `AAAA-MM-JJ`, `heure` `HH:MM:SS`.
public struct MaConvocation: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { reunionId }
    public let reunionId: String
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let nature: String
    public let jour: String
    public let heure: String?
    public let lieu: String?
    public let statut: String
    public let qualite: String
    public let releve: [DecisionConvocation]?
    public let modeleTraduit: ModeleTraduit?
    public let accuseConvocation: Bool?
    public let accuseReleve: Bool?

    public init(reunionId: String, eleveId: String, nom: String, prenom: String, nature: String, jour: String, heure: String? = nil,
                lieu: String? = nil, statut: String, qualite: String, releve: [DecisionConvocation]? = nil, modeleTraduit: ModeleTraduit? = nil,
                accuseConvocation: Bool? = nil, accuseReleve: Bool? = nil) {
        self.reunionId = reunionId; self.eleveId = eleveId; self.nom = nom; self.prenom = prenom; self.nature = nature; self.jour = jour
        self.heure = heure; self.lieu = lieu; self.statut = statut; self.qualite = qualite; self.releve = releve; self.modeleTraduit = modeleTraduit
        self.accuseConvocation = accuseConvocation; self.accuseReleve = accuseReleve
    }
}

public extension ApiClient {
    /// Professeur : élèves de mes classes ayant des mesures en vigueur. Lecture tracée par élève : jamais de rafraîchissement automatique.
    /// « J'ai bien reçu » : `objet` vaut `convocation` ou `releve` (le second seulement une fois le relevé diffusé).
    func accuserConvocation(_ reunionId: String, objet: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/inclusion/mes-convocations/\(seg(reunionId))/accuse", corps: try Self.encodeur.encode(["objet": objet]), cle: cle)
    }

    func mesElevesAmenages() async throws -> [EleveAmenage] { try await get("/inclusion/mes-eleves-amenages") }

    /// Famille et élève : convocations aux réunions ; `langue` (voir `InclusionIn10b.langueDemandee`) ajoute le modèle traduit s'il existe.
    func mesConvocations(langue: String? = nil) async throws -> [MaConvocation] {
        try await get("/inclusion/mes-convocations" + (langue.map { "?langue=\(q($0))" } ?? ""))
    }
}

/// Logique d'écran pure du lot IN10b. Aucune règle métier : le serveur valide.
public enum InclusionIn10b {
    /// Droit qui ouvre la liste du professeur ; le serveur reste juge (403 : « information non disponible »).
    public static let actionListeProfesseur = "amenagements.lire"

    /// Mention obligatoire quand un texte traduit est affiché : la convocation française est la référence.
    public static let mentionTraduction = "Traduction indicative : seul le texte français fait foi."

    /// Langue à demander pour le modèle traduit : la langue de l'interface si ce n'est pas le français et si elle est bien
    /// formée (2 ou 3 lettres minuscules). Sinon `nil` : on n'envoie rien, l'appli garde la langue de l'établissement.
    public static func langueDemandee(_ langueInterface: String?) -> String? {
        guard let l = langueInterface?.trimmingCharacters(in: .whitespaces).lowercased() else { return nil }
        if l == "fr" || !(2...3).contains(l.count) || !l.allSatisfy({ $0 >= "a" && $0 <= "z" }) { return nil }
        return l
    }

    public static func libelleNature(_ nature: String) -> String {
        switch nature {
        case "equipe_educative": return "Équipe éducative"
        case "ess": return "Équipe de suivi de la scolarisation"
        case "suivi": return "Réunion de suivi"
        case "bilan": return "Bilan"
        default: return "Réunion"
        }
    }

    public static func libelleStatut(_ statut: String) -> String {
        switch statut {
        case "planifiee": return "Prévue"
        case "tenue": return "Tenue"
        case "annulee": return "Annulée"
        default: return statut
        }
    }

    public static func libelleQualite(_ qualite: String) -> String {
        switch qualite {
        case "famille": return "Responsable légal"
        case "eleve": return "Élève"
        default: return "Invité"
        }
    }

    public static func libelleDecision(_ d: DecisionConvocation) -> String {
        let mesure = d.mesureLibelle ?? d.mesureCode
        switch d.decision {
        case "mesure_ajoutee": return mesure.map { "Mesure ajoutée : \($0)" } ?? "Mesure ajoutée"
        case "mesure_retiree": return mesure.map { "Mesure retirée : \($0)" } ?? "Mesure retirée"
        case "demande_mdph": return "Demande à la MDPH"
        case "orientation": return "Orientation"
        case "autre": return "Autre décision"
        default: return d.decision
        }
    }

    /// « 12/01/2027 à 14 h 30 » ou « 12/01/2027 » ; format inattendu rendu tel quel.
    public static func quand(_ c: MaConvocation, dateFr: (String) -> String) -> String {
        dateFr(c.jour) + (c.heure.map { " à \(Inclusion.heure($0))" } ?? "")
    }

    /// Le texte traduit n'est montré que s'il vient bien de la langue demandée.
    public static func traductionAffichable(_ c: MaConvocation, langue: String?) -> ModeleTraduit? {
        guard let langue, let m = c.modeleTraduit, m.langue.lowercased() == langue,
              !m.texte.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return nil }
        return m
    }

    public static func aOuvrir(_ liste: [EleveAmenage]) -> Int { liste.filter { !$0.lu }.count }

    public static func nomComplet(_ e: EleveAmenage) -> String { "\(e.prenom) \(e.nom)" }
}
