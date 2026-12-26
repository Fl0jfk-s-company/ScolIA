import Foundation

// Appréciations de bulletin par cours (socle 21, lot V6 ; EVA-195, EVA-200), miroir de `Appreciations.kt`.
// Routes `GET /eva/v6/cours/{id}/serie?periode_id=` et `POST /eva/v6/appreciations`. Le professeur choisit un de ses cours et une période,
// voit chaque élève avec sa moyenne du cours à côté et écrit l'appréciation : brouillon (lui seul) ou validée (imprimée au bulletin). Le
// serveur juge le droit sur le cours, la fenêtre de la période, la longueur, les mots interdits et les conflits de version ; ses
// avertissements de cohérence sont affichés tels quels. L'appréciation générale, la banque de phrases, l'aide de l'IA, l'historique et les
// remarques restent sur le web. Jamais en cache hors ligne.

public struct AppreciationBulletin: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let periodeId: String
    public let eleveId: String
    public let type: String
    public let coursId: String?
    public let texte: String
    /// `brouillon` ou `validee`.
    public let etat: String
    public let version: Int
    public let aideIa: Bool
    public let deMoi: Bool
    public let majLe: String
    public let longueur: Int
    public let limite: Int

    enum CodingKeys: String, CodingKey {
        case id, periodeId, eleveId, type, coursId, texte, etat, version, aideIa, deMoi, majLe, longueur, limite
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        periodeId = try c.decodeIfPresent(String.self, forKey: .periodeId) ?? ""
        eleveId = try c.decodeIfPresent(String.self, forKey: .eleveId) ?? ""
        type = try c.decodeIfPresent(String.self, forKey: .type) ?? "cours"
        coursId = try c.decodeIfPresent(String.self, forKey: .coursId)
        texte = try c.decodeIfPresent(String.self, forKey: .texte) ?? ""
        etat = try c.decode(String.self, forKey: .etat)
        version = try c.decode(Int.self, forKey: .version)
        aideIa = try c.decodeIfPresent(Bool.self, forKey: .aideIa) ?? false
        deMoi = try c.decodeIfPresent(Bool.self, forKey: .deMoi) ?? false
        majLe = try c.decodeIfPresent(String.self, forKey: .majLe) ?? ""
        longueur = try c.decodeIfPresent(Int.self, forKey: .longueur) ?? 0
        limite = try c.decodeIfPresent(Int.self, forKey: .limite) ?? 0
    }

    public init(id: String, periodeId: String = "", eleveId: String = "", type: String = "cours", coursId: String? = nil, texte: String = "",
                etat: String, version: Int, aideIa: Bool = false, deMoi: Bool = false, majLe: String = "", longueur: Int = 0, limite: Int = 0) {
        self.id = id; self.periodeId = periodeId; self.eleveId = eleveId; self.type = type; self.coursId = coursId; self.texte = texte
        self.etat = etat; self.version = version; self.aideIa = aideIa; self.deMoi = deMoi; self.majLe = majLe; self.longueur = longueur
        self.limite = limite
    }
}

public struct ControleAppreciation: Decodable, Equatable, Sendable {
    public let code: String
    public let message: String

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: Cles.self)
        code = try c.decodeIfPresent(String.self, forKey: .code) ?? ""
        message = try c.decode(String.self, forKey: .message)
    }

    public init(code: String = "", message: String) { self.code = code; self.message = message }
    enum Cles: String, CodingKey { case code, message }
}

public struct LigneSerieAppreciation: Decodable, Equatable, Identifiable, Sendable {
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let moyenneM: Int64?
    public let nbComptees: Int
    public let etatPeriode: String?
    public let saisieOuverte: Bool
    public let appreciation: AppreciationBulletin?
    public let brouillonDUnAutre: Bool
    public let controles: [ControleAppreciation]
    public var id: String { eleveId }

    enum CodingKeys: String, CodingKey {
        case eleveId, nom, prenom, moyenneM, nbComptees, etatPeriode, saisieOuverte, appreciation, brouillonDUnAutre, controles
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        eleveId = try c.decode(String.self, forKey: .eleveId)
        nom = try c.decode(String.self, forKey: .nom)
        prenom = try c.decode(String.self, forKey: .prenom)
        moyenneM = try c.decodeIfPresent(Int64.self, forKey: .moyenneM)
        nbComptees = try c.decodeIfPresent(Int.self, forKey: .nbComptees) ?? 0
        etatPeriode = try c.decodeIfPresent(String.self, forKey: .etatPeriode)
        saisieOuverte = try c.decodeIfPresent(Bool.self, forKey: .saisieOuverte) ?? false
        appreciation = try c.decodeIfPresent(AppreciationBulletin.self, forKey: .appreciation)
        brouillonDUnAutre = try c.decodeIfPresent(Bool.self, forKey: .brouillonDUnAutre) ?? false
        controles = try c.decodeIfPresent([ControleAppreciation].self, forKey: .controles) ?? []
    }

    public init(eleveId: String, nom: String, prenom: String, moyenneM: Int64? = nil, nbComptees: Int = 0, etatPeriode: String? = nil,
                saisieOuverte: Bool = false, appreciation: AppreciationBulletin? = nil, brouillonDUnAutre: Bool = false,
                controles: [ControleAppreciation] = []) {
        self.eleveId = eleveId; self.nom = nom; self.prenom = prenom; self.moyenneM = moyenneM; self.nbComptees = nbComptees
        self.etatPeriode = etatPeriode; self.saisieOuverte = saisieOuverte; self.appreciation = appreciation
        self.brouillonDUnAutre = brouillonDUnAutre; self.controles = controles
    }
}

public struct SerieAppreciations: Decodable, Equatable, Sendable {
    public let coursId: String
    public let periodeId: String
    public let libelle: String
    public let peutSaisir: Bool
    public let limite: Int
    public let eleves: [LigneSerieAppreciation]

    enum CodingKeys: String, CodingKey { case coursId, periodeId, libelle, peutSaisir, limite, eleves }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        coursId = try c.decode(String.self, forKey: .coursId)
        periodeId = try c.decode(String.self, forKey: .periodeId)
        libelle = try c.decode(String.self, forKey: .libelle)
        peutSaisir = try c.decodeIfPresent(Bool.self, forKey: .peutSaisir) ?? false
        limite = try c.decodeIfPresent(Int.self, forKey: .limite) ?? 0
        eleves = try c.decodeIfPresent([LigneSerieAppreciation].self, forKey: .eleves) ?? []
    }

    public init(coursId: String, periodeId: String, libelle: String, peutSaisir: Bool = false, limite: Int = 0, eleves: [LigneSerieAppreciation] = []) {
        self.coursId = coursId; self.periodeId = periodeId; self.libelle = libelle; self.peutSaisir = peutSaisir
        self.limite = limite; self.eleves = eleves
    }
}

public struct SaisieAppreciationCorps: Encodable, Equatable, Sendable {
    public let periodeId: String
    public let eleveId: String
    public let type: String
    public let coursId: String
    public let texte: String
    public let valider: Bool
    public let versionAttendue: Int?
    public init(periodeId: String, eleveId: String, type: String, coursId: String, texte: String, valider: Bool, versionAttendue: Int?) {
        self.periodeId = periodeId; self.eleveId = eleveId; self.type = type; self.coursId = coursId; self.texte = texte
        self.valider = valider; self.versionAttendue = versionAttendue
    }
}

public struct AppreciationEnregistree: Decodable, Equatable, Sendable {
    public let appreciation: AppreciationBulletin
    public let controles: [ControleAppreciation]

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: Cles.self)
        appreciation = try c.decode(AppreciationBulletin.self, forKey: .appreciation)
        controles = try c.decodeIfPresent([ControleAppreciation].self, forKey: .controles) ?? []
    }

    public init(appreciation: AppreciationBulletin, controles: [ControleAppreciation] = []) { self.appreciation = appreciation; self.controles = controles }
    enum Cles: String, CodingKey { case appreciation, controles }
}

public extension ApiClient {
    func serieAppreciations(coursId: String, periodeId: String) async throws -> SerieAppreciations {
        try await get("/eva/v6/cours/\(seg(coursId))/serie?periode_id=\(q(periodeId))")
    }

    func saisirAppreciation(_ corps: SaisieAppreciationCorps, cle: String? = nil) async throws -> AppreciationEnregistree {
        try decoder(try await envoyer("POST", "/eva/v6/appreciations", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}

public extension Module {
    static let appreciations = Module(id: "appreciations", titre: "Appréciations de bulletin", ordre: 281, symbole: "text.badge.checkmark")
}

public enum Appreciations {
    /// Le professeur qui enseigne ; le serveur juge le droit sur chaque cours.
    public static let declaration = DeclarationModule(.appreciations) { $0.profil == .personnel && $0.enseigne }

    public static let familleIntention = "appreciation:"
    public static let texteRequis = "Écrivez l'appréciation."
    public static let conflit = "Cette appréciation a changé entre-temps. Fermez la fenêtre, relisez le texte à jour et recommencez."
    public static let refus = "Vous ne pouvez pas écrire cette appréciation (période fermée ou cours qui n'est pas le vôtre)."
    public static let resteWeb = "Appréciation générale, banque de phrases, aide à la rédaction et historique : sur le web."
    public static let typeCours = "cours"

    public static func libelleEtat(_ l: LigneSerieAppreciation) -> String {
        guard let a = l.appreciation else { return l.brouillonDUnAutre ? "Brouillon d'un collègue" : "Sans appréciation" }
        switch a.etat {
        case "validee": return "Validée"
        case "brouillon": return "Brouillon"
        default: return a.etat
        }
    }

    public static func nomComplet(_ l: LigneSerieAppreciation) -> String { "\(l.prenom) \(l.nom)".trimmingCharacters(in: .whitespaces) }

    /// « 12,50 » ou « — » : même règle que le suivi des évaluations.
    public static func moyenne(_ l: LigneSerieAppreciation) -> String { SuiviEvaluations.moyenne(l.moyenneM) }

    public static func resume(_ s: SerieAppreciations) -> String {
        let total = s.eleves.count
        if total == 0 { return "Aucun élève dans ce cours sur la période." }
        let faites = s.eleves.filter { $0.appreciation?.etat == "validee" }.count
        let pluriel = faites > 1 ? "s" : ""
        return "\(faites) appréciation\(pluriel) validée\(pluriel) sur \(total)."
    }

    /// L'élève peut recevoir une appréciation maintenant (droit sur le cours et fenêtre de la période ouverte).
    public static func peutEcrire(_ s: SerieAppreciations, _ l: LigneSerieAppreciation) -> Bool { s.peutSaisir && l.saisieOuverte }

    public static func limite(_ s: SerieAppreciations, _ l: LigneSerieAppreciation) -> Int {
        if let n = l.appreciation?.limite, n > 0 { return n }
        return s.limite
    }

    public static func texteInitial(_ l: LigneSerieAppreciation) -> String { l.appreciation?.texte ?? "" }

    public static func nettoyer(_ texte: String) -> String {
        texte.replacingOccurrences(of: "\r\n", with: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// Erreur de saisie à afficher avant l'envoi, ou `nil` ; le serveur contrôle aussi (longueur, mots interdits).
    public static func erreur(_ texte: String, limite: Int) -> String? {
        let t = nettoyer(texte)
        if t.isEmpty { return texteRequis }
        if limite > 0 && t.count > limite { return "Au plus \(limite) caractères (\(t.count) saisis)." }
        return nil
    }

    public static func corps(_ s: SerieAppreciations, _ l: LigneSerieAppreciation, texte: String, valider: Bool) -> SaisieAppreciationCorps {
        SaisieAppreciationCorps(periodeId: s.periodeId, eleveId: l.eleveId, type: typeCours, coursId: s.coursId, texte: nettoyer(texte),
                                valider: valider, versionAttendue: l.appreciation?.version)
    }

    /// Même saisie (cours, période, élève, texte, validation) : même clé, donc un renvoi n'écrit pas deux versions.
    public static func intention(_ c: SaisieAppreciationCorps) -> String {
        "appreciation:\(c.coursId):\(c.periodeId):\(c.eleveId):\(c.valider):\(c.versionAttendue ?? 0)\u{1F}\(c.texte)"
    }

    public static func libelleEnregistree(_ r: AppreciationEnregistree) -> String {
        r.appreciation.etat == "validee" ? "Appréciation validée." : "Brouillon enregistré."
    }
}
