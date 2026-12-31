import Foundation

// Compétences (socle 22, lot C10, avec C7 : échelles CECRL/LSL et motif interne d'un « non évaluable »), miroir de
// `Competences.kt`. Sources : `ent-types/src/competences.rs` et `competences_suivi.rs`. Le serveur décide de tout (droit,
// période, échelle, version en vigueur) ; l'appli met en forme et contrôle la saisie avec les mêmes listes fermées. Données
// scolaires d'un élève : jamais de cache hors ligne (préfixe `/competences/`), jamais dans les journaux. Le motif interne
// d'un « non évaluable » n'est rendu par le serveur qu'au personnel ; l'appli ne l'affiche jamais ailleurs que dans cette vue du personnel.
// La lecture par la famille est dans `CompetencesFamille.swift`.

public struct NiveauEchelle: Decodable, Equatable, Sendable {
    public let rang: Int
    public let code: String
    public let libelle: String
    public init(rang: Int, code: String, libelle: String) { self.rang = rang; self.code = code; self.libelle = libelle }
}

public struct EchelleCompetence: Decodable, Equatable, Sendable {
    public let code: String
    public let libelle: String
    public let niveaux: [NiveauEchelle]
    public init(code: String, libelle: String, niveaux: [NiveauEchelle] = []) { self.code = code; self.libelle = libelle; self.niveaux = niveaux }
}

/// `GET /competences/national` : seules les échelles servent ici.
public struct ReferentielNational: Decodable, Equatable, Sendable {
    public let echelles: [EchelleCompetence]
    public init(echelles: [EchelleCompetence]) { self.echelles = echelles }
}

public struct VersionReferentiel: Decodable, Equatable, Sendable {
    public let id: String
    public let numero: Int
    public let etat: String
    public init(id: String, numero: Int, etat: String) { self.id = id; self.numero = numero; self.etat = etat }
}

public struct ReferentielCompetence: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let code: String
    public let libelle: String
    public let versions: [VersionReferentiel]
    public init(id: String, code: String, libelle: String, versions: [VersionReferentiel] = []) {
        self.id = id; self.code = code; self.libelle = libelle; self.versions = versions
    }
}

public struct ElementCompetence: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let nature: String
    public let code: String
    public let libelleOfficiel: String
    public let retireLe: String?
    public let ordre: Int
    public init(id: String, nature: String, code: String, libelleOfficiel: String, retireLe: String? = nil, ordre: Int = 0) {
        self.id = id; self.nature = nature; self.code = code; self.libelleOfficiel = libelleOfficiel; self.retireLe = retireLe; self.ordre = ordre
    }
    enum CodingKeys: String, CodingKey { case id, nature, code, libelleOfficiel, retireLe, ordre }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        nature = try c.decode(String.self, forKey: .nature)
        code = try c.decode(String.self, forKey: .code)
        libelleOfficiel = try c.decode(String.self, forKey: .libelleOfficiel)
        retireLe = try c.decodeIfPresent(String.self, forKey: .retireLe)
        ordre = try c.decodeIfPresent(Int.self, forKey: .ordre) ?? 0
    }
}

public struct VersionDetail: Decodable, Equatable, Sendable {
    public let version: VersionReferentiel
    public let elements: [ElementCompetence]
    public init(version: VersionReferentiel, elements: [ElementCompetence]) { self.version = version; self.elements = elements }
}

/// `GET /competences/elements/{id}/echelle` : `echelle` absente : l'élément suit l'échelle de l'année de l'élève.
public struct EchelleElement: Decodable, Equatable, Sendable {
    public let elementId: String
    public let echelle: String?
}

public struct Positionnement: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let elementId: String
    public let elementCode: String
    public let elementLibelle: String
    public let composante: String?
    public let date: String
    public let statut: String
    public let niveauCode: String?
    public let niveauLibelle: String?
    public let echelleCode: String?
    /// Personnel seulement (CC-17) : le serveur ne le rend ni à la famille ni à l'élève.
    public let motifNonEvaluable: String?
    public let version: Int
    public let annuleLe: String?
    public let elementRetire: Bool

    enum CodingKeys: String, CodingKey {
        case id, elementId, elementCode, elementLibelle, composante, date, statut, niveauCode, niveauLibelle, echelleCode
        case motifNonEvaluable, version, annuleLe, elementRetire
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        elementId = try c.decode(String.self, forKey: .elementId)
        elementCode = try c.decode(String.self, forKey: .elementCode)
        elementLibelle = try c.decode(String.self, forKey: .elementLibelle)
        composante = try c.decodeIfPresent(String.self, forKey: .composante)
        date = try c.decode(String.self, forKey: .date)
        statut = try c.decode(String.self, forKey: .statut)
        niveauCode = try c.decodeIfPresent(String.self, forKey: .niveauCode)
        niveauLibelle = try c.decodeIfPresent(String.self, forKey: .niveauLibelle)
        echelleCode = try c.decodeIfPresent(String.self, forKey: .echelleCode)
        motifNonEvaluable = try c.decodeIfPresent(String.self, forKey: .motifNonEvaluable)
        version = try c.decodeIfPresent(Int.self, forKey: .version) ?? 1
        annuleLe = try c.decodeIfPresent(String.self, forKey: .annuleLe)
        elementRetire = try c.decodeIfPresent(Bool.self, forKey: .elementRetire) ?? false
    }

    public init(id: String, elementId: String, elementCode: String? = nil, elementLibelle: String? = nil, composante: String? = nil, date: String = "2026-12-01",
                statut: String = "positionne", niveauCode: String? = "b1", niveauLibelle: String? = nil, echelleCode: String? = nil,
                motifNonEvaluable: String? = nil, version: Int = 1, annuleLe: String? = nil, elementRetire: Bool = false) {
        self.id = id; self.elementId = elementId; self.elementCode = elementCode ?? "E\(elementId)"; self.elementLibelle = elementLibelle ?? "Élément \(elementId)"
        self.composante = composante; self.date = date; self.statut = statut; self.niveauCode = niveauCode; self.niveauLibelle = niveauLibelle
        self.echelleCode = echelleCode; self.motifNonEvaluable = motifNonEvaluable; self.version = version; self.annuleLe = annuleLe; self.elementRetire = elementRetire
    }
}

public struct PositionnerBody: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let elementId: String
    public let date: String?
    public let statut: String
    public let niveau: String?
    public let motif: String?

    public init(eleveId: String, elementId: String, date: String?, statut: String, niveau: String?, motif: String?) {
        self.eleveId = eleveId; self.elementId = elementId; self.date = date
        self.statut = statut; self.niveau = niveau; self.motif = motif
    }
}

/// `GET /competences/cours` : les cours sur lesquels on saisit (saisie rapide, CMP-120).
public struct CoursCompetences: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let libelle: String
    public let cibleCode: String
}

public struct EleveCours: Decodable, Equatable, Identifiable, Sendable {
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public var id: String { eleveId }
}

struct AnnulerPositionnementBody: Encodable { let motif: String }

/// Saisie contrôlée, prête à partir ; ou l'erreur par champ.
public struct SaisiePositionnement: Equatable, Sendable {
    public let corps: PositionnerBody?
    public let erreurs: [String: String]
}

public extension ApiClient {
    func competencesCours() async throws -> [CoursCompetences] { try await get("/competences/cours") }
    func competencesCoursEleves(_ coursId: String) async throws -> [EleveCours] { try await get("/competences/cours/\(seg(coursId))/eleves") }
    func competencesNational() async throws -> ReferentielNational { try await get("/competences/national") }
    func competencesReferentiels() async throws -> [ReferentielCompetence] { try await get("/competences/referentiels") }
    func competencesVersion(_ versionId: String) async throws -> VersionDetail { try await get("/competences/versions/\(seg(versionId))") }
    func competencesEchelleElement(_ elementId: String) async throws -> EchelleElement { try await get("/competences/elements/\(seg(elementId))/echelle") }
    func competencesPositionnements(_ eleveId: String) async throws -> [Positionnement] { try await get("/competences/eleves/\(seg(eleveId))/positionnements") }

    /// `cle` : même clé pour la même saisie tant que l'issue est incertaine (voir `ClesIntention`).
    func positionner(_ corps: PositionnerBody, cle: String? = nil) async throws -> Positionnement {
        try decoder(try await envoyer("POST", "/competences/positionnements", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func annulerPositionnement(_ id: String, motif: String, cle: String? = nil) async throws -> Positionnement {
        try decoder(try await envoyer("POST", "/competences/positionnements/\(seg(id))/annulation", corps: try Self.encodeur.encode(AnnulerPositionnementBody(motif: motif)), cle: cle))
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur valide.
public enum CompetencesPersonnel {
    public static let prefixeChemins = "/competences/"
    public static let actionEvaluer = "competences.evaluer"
    public static let statutPositionne = "positionne"
    public static let statutNonEvaluable = "non_evaluable"
    /// « Absent » et « dispensé » viennent de l'évaluation (R-C5) : ils ne se saisissent pas.
    public static let statutsSaisie = ["positionne", "non_evalue", "non_evaluable"]
    public static let motifsNonEvaluable = ["allophone_premiere_annee", "adaptation_dispositif", "autre"]
    public static let motifsAnnulation = ["erreur_saisie", "mauvais_eleve", "mauvais_element", "autre"]
    /// Après une erreur de transport : l'issue est incertaine, renvoyer rejoue la même clé (sans doublon).
    public static let messageCoupure = "La connexion a échoué : le positionnement n'est peut-être pas parti. Renvoyez-le sans rien modifier (il ne sera pas enregistré deux fois)."

    public static func libelleStatut(_ s: String) -> String {
        switch s {
        case "positionne": return "Positionné"
        case "non_evalue": return "Non évalué"
        case "non_evaluable": return "Non évaluable"
        case "absent": return "Absent"
        case "dispense": return "Dispensé"
        default: return s
        }
    }

    public static func libelleMotifNonEvaluable(_ m: String) -> String {
        switch m {
        case "allophone_premiere_annee": return "Élève allophone, première année en France"
        case "adaptation_dispositif": return "Adaptation liée à un dispositif"
        case "autre": return "Autre motif"
        default: return m
        }
    }

    public static func libelleMotifAnnulation(_ m: String) -> String {
        switch m {
        case "erreur_saisie": return "Erreur de saisie"
        case "mauvais_eleve": return "Mauvais élève"
        case "mauvais_element": return "Mauvais élément"
        case "autre": return "Autre motif"
        default: return m
        }
    }

    public static func libelleEchelle(_ code: String?) -> String {
        switch code {
        case nil: return "Échelle de l'année"
        case "cecrl": return "CECRL (langues vivantes)"
        case "lsl": return "Livret scolaire du lycée"
        case "acquis": return "Acquis du référentiel de diplôme"
        default: return code ?? ""
        }
    }

    public static func versionEnVigueur(_ r: ReferentielCompetence) -> VersionReferentiel? { r.versions.first { $0.etat == "publiee" } }

    /// Éléments qu'on peut positionner : version publiée, élément non retiré, jamais un simple bloc. Triés par ordre puis code.
    public static func elementsPositionnables(_ v: VersionDetail) -> [ElementCompetence] {
        guard v.version.etat == "publiee" else { return [] }
        return v.elements.filter { $0.retireLe == nil && $0.nature != "bloc" }.sorted { ($0.ordre, $0.code) < ($1.ordre, $1.code) }
    }

    /// Échelle imposée par l'élément, sinon `nil` (l'élève est positionné sur l'échelle de son niveau).
    public static func echelleImposee(_ echelles: [EchelleCompetence], propre: String?) -> EchelleCompetence? {
        guard let propre else { return nil }
        return echelles.first { $0.code == propre }
    }

    public static func niveauxTries(_ e: EchelleCompetence) -> [NiveauEchelle] { e.niveaux.sorted { $0.rang < $1.rang } }

    public static func aideEchelle(_ imposee: EchelleCompetence?) -> String {
        if let imposee { return "Cet élément se positionne sur l'échelle « \(imposee.libelle) » : le référentiel l'impose." }
        return "Cet élément suit l'échelle de l'année du niveau de l'élève ; le serveur refuse un niveau d'une autre échelle."
    }

    /// Contrôle local avant l'envoi (mêmes règles que le serveur, qui revérifie tout).
    public static func verifier(eleveId: String, elementId: String?, statut: String, niveau: String?, motif: String?, aujourdhui: String, date: String? = nil) -> SaisiePositionnement {
        var e: [String: String] = [:]
        let el = (elementId ?? "").trimmingCharacters(in: .whitespaces)
        if el.isEmpty { e["element"] = "Choisissez l'élément à positionner." }
        if !statutsSaisie.contains(statut) { e["statut"] = "Choisissez un statut de la liste." }
        let n = (niveau ?? "").trimmingCharacters(in: .whitespaces)
        if statut == statutPositionne && n.isEmpty { e["niveau"] = "Choisissez un niveau : un élève positionné a toujours un niveau." }
        if statut != statutPositionne && !n.isEmpty { e["niveau"] = "Un statut « non évalué » ou « non évaluable » n'a pas de niveau." }
        let m = (motif ?? "").trimmingCharacters(in: .whitespaces)
        if statut == statutNonEvaluable {
            if !motifsNonEvaluable.contains(m) { e["motif"] = "Choisissez le motif : il reste interne à l'équipe." }
        } else if !m.isEmpty {
            e["motif"] = "Seul un « non évaluable » a un motif."
        }
        let d = (date ?? "").trimmingCharacters(in: .whitespaces)
        if !d.isEmpty {
            if d.range(of: #"^\d{4}-\d{2}-\d{2}$"#, options: .regularExpression) == nil { e["date"] = "Date invalide." }
            else if d > aujourdhui { e["date"] = "Un positionnement n'est pas daté dans le futur." }
        }
        if !e.isEmpty { return SaisiePositionnement(corps: nil, erreurs: e) }
        return SaisiePositionnement(
            corps: PositionnerBody(eleveId: eleveId, elementId: el, date: d.isEmpty ? nil : d, statut: statut, niveau: n.isEmpty ? nil : n,
                                   motif: statut == statutNonEvaluable ? m : nil),
            erreurs: [:])
    }

    /// Intention d'écriture (clé d'idempotence) : la même saisie rejouée garde la même clé tant que l'issue est incertaine.
    public static func intention(_ c: PositionnerBody) -> String {
        "positionner:\(c.eleveId):\(c.elementId):\(c.date ?? ""):\(c.statut):\(c.niveau ?? ""):\(c.motif ?? "")"
    }

    public static func intentionAnnulation(_ id: String, motif: String) -> String { "annuler-positionnement:\(id):\(motif)" }

    public static func estActif(_ p: Positionnement) -> Bool { p.annuleLe == nil }

    /// Personnel : les actifs d'abord (du plus récent au plus ancien), les annulés ensuite ; rien n'est caché.
    public static func classer(_ l: [Positionnement]) -> [Positionnement] {
        l.sorted { a, b in
            if estActif(a) != estActif(b) { return estActif(a) }
            if a.date != b.date { return a.date > b.date }
            return a.elementCode < b.elementCode
        }
    }

    private static func niveauLisible(_ p: Positionnement) -> String? { p.niveauLibelle ?? p.niveauCode }

    /// Phrase du personnel (lue par VoiceOver) : le motif interne y figure, c'est une vue réservée à l'équipe.
    public static func phrasePersonnel(_ p: Positionnement, dateFr: (String) -> String) -> String {
        var s = p.elementLibelle + ", "
        s += niveauLisible(p).map { "\(libelleStatut(p.statut).lowercased()) : \($0)" } ?? libelleStatut(p.statut).lowercased()
        s += ", le " + dateFr(p.date)
        if let m = p.motifNonEvaluable { s += ", motif interne : " + libelleMotifNonEvaluable(m).lowercased() }
        if p.annuleLe != nil { s += ", annulé" }
        if p.elementRetire { s += ", élément retiré du référentiel" }
        return s
    }
}

extension Module {
    /// Positionner un élève (socle 22) : personnel qui a le droit `competences.evaluer`. Miroir de `MODULE_POSITIONNER_COMPETENCES`.
    public static let positionnerCompetences = Module(id: "positionnerCompetences", titre: "Positionner", ordre: 238, symbole: "checkmark.seal")
}

extension DeclarationModule {
    public static let positionnerCompetences = DeclarationModule(.positionnerCompetences) {
        $0.profil == .personnel && $0.a(CompetencesPersonnel.actionEvaluer)
    }
}
