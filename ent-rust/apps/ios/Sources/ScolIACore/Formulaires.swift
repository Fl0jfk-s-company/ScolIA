import Foundation

// Formulaires à remplir (socle 18, lots FO2 à FO3), miroir de `Formulaires.kt`. Sources : `ent-db/src/frm_reponse.rs`,
// `frm_moteur.rs`, `ent-api/src/formulaires_s18.rs`. Le répondant est calculé par le serveur ; les réponses peuvent
// toucher à la vie privée : jamais en cache hors ligne, jamais dans les journaux.

/// `GET /frm/a-repondre` : un formulaire publié à remplir pour un élève.
public struct ARepondre: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { formulaireId + eleveId }
    public let formulaireId: String
    public let titre: String
    public let eleveId: String
    public let echeance: String?
    public let dejaRepondu: Bool
    /// Sondage anonyme (FO4) : une participation par personne, aucune correction, réponse non reliée au nom.
    public let anonyme: Bool
    public init(formulaireId: String, titre: String, eleveId: String, echeance: String? = nil, dejaRepondu: Bool = false, anonyme: Bool = false) {
        self.formulaireId = formulaireId; self.titre = titre; self.eleveId = eleveId; self.echeance = echeance; self.dejaRepondu = dejaRepondu
        self.anonyme = anonyme
    }
    enum CodingKeys: String, CodingKey { case formulaireId, titre, eleveId, echeance, dejaRepondu, anonyme }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        formulaireId = try c.decode(String.self, forKey: .formulaireId)
        titre = try c.decode(String.self, forKey: .titre)
        eleveId = try c.decode(String.self, forKey: .eleveId)
        echeance = try c.decodeIfPresent(String.self, forKey: .echeance)
        dejaRepondu = try c.decodeIfPresent(Bool.self, forKey: .dejaRepondu) ?? false
        anonyme = try c.decodeIfPresent(Bool.self, forKey: .anonyme) ?? false
    }
}

public struct FrmOption: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let libelle: String
    public init(id: String, libelle: String) { self.id = id; self.libelle = libelle }
}

public struct FrmCondition: Decodable, Equatable, Sendable {
    public let dependDeQuestionId: String
    public let optionId: String
    /// `egal` ou `different`.
    public let operateur: String
    public init(dependDeQuestionId: String, optionId: String, operateur: String) {
        self.dependDeQuestionId = dependDeQuestionId; self.optionId = optionId; self.operateur = operateur
    }
}

public struct FrmQuestion: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let type: String
    public let libelle: String
    public let aide: String?
    public let obligatoire: Bool
    public let minNombre: Double?
    public let maxNombre: Double?
    public let longueurMax: Int?
    public let objetAccordCode: String?
    public let options: [FrmOption]
    public let lignes: [FrmOption]
    public let conditions: [FrmCondition]

    enum CodingKeys: String, CodingKey { case id, type, libelle, aide, obligatoire, minNombre, maxNombre, longueurMax, objetAccordCode, options, lignes, conditions }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        type = try c.decode(String.self, forKey: .type)
        libelle = try c.decode(String.self, forKey: .libelle)
        aide = try c.decodeIfPresent(String.self, forKey: .aide)
        obligatoire = try c.decodeIfPresent(Bool.self, forKey: .obligatoire) ?? false
        minNombre = try c.decodeIfPresent(Double.self, forKey: .minNombre)
        maxNombre = try c.decodeIfPresent(Double.self, forKey: .maxNombre)
        longueurMax = try c.decodeIfPresent(Int.self, forKey: .longueurMax)
        objetAccordCode = try c.decodeIfPresent(String.self, forKey: .objetAccordCode)
        options = try c.decodeIfPresent([FrmOption].self, forKey: .options) ?? []
        lignes = try c.decodeIfPresent([FrmOption].self, forKey: .lignes) ?? []
        conditions = try c.decodeIfPresent([FrmCondition].self, forKey: .conditions) ?? []
    }

    public init(id: String, type: String, libelle: String, aide: String? = nil, obligatoire: Bool = false, minNombre: Double? = nil,
                maxNombre: Double? = nil, longueurMax: Int? = nil, objetAccordCode: String? = nil, options: [FrmOption] = [],
                lignes: [FrmOption] = [], conditions: [FrmCondition] = []) {
        self.id = id; self.type = type; self.libelle = libelle; self.aide = aide; self.obligatoire = obligatoire
        self.minNombre = minNombre; self.maxNombre = maxNombre; self.longueurMax = longueurMax; self.objetAccordCode = objetAccordCode
        self.options = options; self.lignes = lignes; self.conditions = conditions
    }
}

public struct FrmSection: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let titre: String
    public let aide: String?
    public let questions: [FrmQuestion]
    enum CodingKeys: String, CodingKey { case id, titre, aide, questions }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        titre = try c.decode(String.self, forKey: .titre)
        aide = try c.decodeIfPresent(String.self, forKey: .aide)
        questions = try c.decodeIfPresent([FrmQuestion].self, forKey: .questions) ?? []
    }
    public init(id: String, titre: String, aide: String? = nil, questions: [FrmQuestion]) {
        self.id = id; self.titre = titre; self.aide = aide; self.questions = questions
    }
}

/// `GET /frm/{id}/eleves/{eleve_id}` : la version publiée, telle que la voit le répondant.
public struct FrmStructure: Decodable, Equatable, Sendable {
    public let formulaireId: String
    public let versionId: String
    public let sections: [FrmSection]
    enum CodingKeys: String, CodingKey { case formulaireId, versionId, sections }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        formulaireId = try c.decode(String.self, forKey: .formulaireId)
        versionId = try c.decode(String.self, forKey: .versionId)
        sections = try c.decodeIfPresent([FrmSection].self, forKey: .sections) ?? []
    }
    public init(formulaireId: String, versionId: String, sections: [FrmSection]) {
        self.formulaireId = formulaireId; self.versionId = versionId; self.sections = sections
    }
}

public struct FrmValeurBody: Codable, Equatable, Sendable {
    public let questionId: String
    public var optionIds: [String]
    public var texte: String?
    public var nombre: Double?
    /// `AAAA-MM-JJ`.
    public var date: String?
    /// `HH:MM:SS` : le serveur n'accepte pas `HH:MM`.
    public var heure: String?
    public var confirme: Bool?
    public init(questionId: String, optionIds: [String] = [], texte: String? = nil, nombre: Double? = nil, date: String? = nil,
                heure: String? = nil, confirme: Bool? = nil) {
        self.questionId = questionId; self.optionIds = optionIds; self.texte = texte; self.nombre = nombre
        self.date = date; self.heure = heure; self.confirme = confirme
    }
}

/// Corps de `POST /frm/{id}/repondre`. Les questions « accord » restent sur le web.
public struct FrmReponseBody: Codable, Equatable, Sendable {
    public let eleveId: String
    public let valeurs: [FrmValeurBody]
    public init(eleveId: String, valeurs: [FrmValeurBody]) { self.eleveId = eleveId; self.valeurs = valeurs }
}

/// Corps de `POST /frm/{id}/repondre-anonyme` : aucune référence à un élève.
public struct FrmReponseAnonymeBody: Codable, Equatable, Sendable {
    public let valeurs: [FrmValeurBody]
    public init(valeurs: [FrmValeurBody]) { self.valeurs = valeurs }
}

public struct FrmRecuAnonyme: Decodable, Equatable, Sendable {
    public let enregistre: Bool
}

public struct FrmRecu: Decodable, Equatable, Sendable {
    public let soumissionId: String
    public let remplaceUneReponse: Bool
    /// Participation à un sondage anonyme : rien n'est renvoyé qui permette de retrouver la réponse.
    public let anonyme: Bool
    enum CodingKeys: String, CodingKey { case soumissionId, remplaceUneReponse }
    public init(soumissionId: String, remplaceUneReponse: Bool = false, anonyme: Bool = false) {
        self.soumissionId = soumissionId; self.remplaceUneReponse = remplaceUneReponse; self.anonyme = anonyme
    }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        soumissionId = try c.decode(String.self, forKey: .soumissionId)
        remplaceUneReponse = try c.decodeIfPresent(Bool.self, forKey: .remplaceUneReponse) ?? false
        anonyme = false
    }
    public init(soumissionId: String, remplaceUneReponse: Bool = false) { self.soumissionId = soumissionId; self.remplaceUneReponse = remplaceUneReponse }
}

/// Ce que la personne a saisi pour une question : tout en texte.
public struct FrmSaisie: Equatable, Sendable {
    public var texte: String
    public var options: Set<String>
    public var confirme: Bool
    public init(texte: String = "", options: Set<String> = [], confirme: Bool = false) {
        self.texte = texte; self.options = options; self.confirme = confirme
    }
}

/// Logique d'écran pure (testée sans interface). Le serveur valide tout de nouveau et reste la référence.
public enum Formulaires {
    /// Chemins de ce lot : aucune lecture ne doit passer par le cache hors ligne.
    public static let prefixeChemins = "/frm/"
    public static let messageCoupure = "La connexion a échoué : la réponse n'est peut-être pas partie. Renvoyez-la sans la modifier (elle ne sera pas enregistrée deux fois) ou rouvrez le formulaire pour vérifier."

    private static let texte: Set<String> = ["texte_court", "texte_long"]
    private static let unChoix: Set<String> = ["choix_unique", "liste", "oui_non"]
    private static let prisEnCharge: Set<String> = texte.union(unChoix).union(["choix_multiple", "nombre", "echelle", "date", "heure", "prise_connaissance"])

    /// Grilles, classements et accords (autorisations) se remplissent sur le web.
    public static func priseEnCharge(_ q: FrmQuestion) -> Bool { prisEnCharge.contains(q.type) && q.objetAccordCode == nil }
    /// Simple texte d'information : le serveur n'y attend aucune réponse.
    public static func informationSeule(_ q: FrmQuestion) -> Bool { q.type == "information" }
    public static func choixUnique(_ q: FrmQuestion) -> Bool { unChoix.contains(q.type) }
    public static func choixMultiple(_ q: FrmQuestion) -> Bool { q.type == "choix_multiple" }
    public static func texteLong(_ q: FrmQuestion) -> Bool { q.type == "texte_long" }
    public static func numerique(_ q: FrmQuestion) -> Bool { q.type == "nombre" || q.type == "echelle" }

    public static func net(_ s: String) -> String {
        s.replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\r", with: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// Questions affichées selon les réponses données ; même règle que le serveur (`questions_visibles`, une seule passe).
    public static func visibles(_ s: FrmStructure, _ saisies: [String: FrmSaisie]) -> Set<String> {
        var v = Set<String>()
        for sec in s.sections {
            for q in sec.questions {
                let ok = q.conditions.allSatisfy { c in
                    let choisie = v.contains(c.dependDeQuestionId) && (saisies[c.dependDeQuestionId]?.options.contains(c.optionId) ?? false)
                    return c.operateur == "egal" ? choisie : !choisie
                }
                if ok { v.insert(q.id) }
            }
        }
        return v
    }

    public static func questionsVisibles(_ s: FrmStructure, _ saisies: [String: FrmSaisie]) -> [FrmQuestion] {
        let v = visibles(s, saisies)
        return s.sections.flatMap { $0.questions }.filter { v.contains($0.id) }
    }

    private static func dateValide(_ j: Int, _ m: Int, _ a: Int) -> Bool {
        guard (1...12).contains(m), j >= 1, a >= 1 else { return false }
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = TimeZone(identifier: "UTC")!
        guard let d = cal.date(from: DateComponents(year: a, month: m, day: 1)), let n = cal.range(of: .day, in: .month, for: d)?.count else { return false }
        return j <= n
    }

    /// `jj/mm/aaaa` ou `aaaa-mm-jj` vers `aaaa-mm-jj` ; `nil` si illisible.
    public static func dateIso(_ saisie: String) -> String? {
        let t = saisie.trimmingCharacters(in: .whitespaces)
        func nombres(_ separateurs: CharacterSet) -> [Int]? {
            let p = t.components(separatedBy: separateurs)
            guard p.count == 3, p.allSatisfy({ !$0.isEmpty && $0.allSatisfy(\.isASCII) && $0.allSatisfy(\.isNumber) }) else { return nil }
            return p.compactMap { Int($0) }
        }
        var j = 0, m = 0, a = 0
        if t.contains("-"), let p = nombres(["-"]), t.split(separator: "-").first?.count == 4 { a = p[0]; m = p[1]; j = p[2] }
        else if let p = nombres(["/", ".", "-"]), t.split(whereSeparator: { "/.-".contains($0) }).last?.count == 4 { j = p[0]; m = p[1]; a = p[2] }
        else { return nil }
        guard dateValide(j, m, a) else { return nil }
        return String(format: "%04d-%02d-%02d", a, m, j)
    }

    /// `8:30`, `08:30`, `8h30`, `8 h 30` ou `8h` vers `08:30:00` ; `nil` si illisible.
    public static func heureIso(_ saisie: String) -> String? {
        let t = saisie.trimmingCharacters(in: .whitespaces).lowercased().replacingOccurrences(of: " ", with: "")
        guard t.contains(":") || t.contains("h") else { return nil }
        let p = t.split(separator: ":", omittingEmptySubsequences: false).flatMap { $0.split(separator: "h", omittingEmptySubsequences: false) }.map(String.init)
        guard (1...2).contains(p.count), let h = Int(p[0]), p[0].allSatisfy(\.isASCII) else { return nil }
        var mn = 0
        if p.count == 2, !p[1].isEmpty {
            guard p[1].count == 2, p[1].allSatisfy(\.isASCII), let x = Int(p[1]) else { return nil }
            mn = x
        }
        guard (0...23).contains(h), (0...59).contains(mn) else { return nil }
        return String(format: "%02d:%02d:00", h, mn)
    }

    /// Nombre saisi avec une virgule ou un point ; `nil` si illisible ou non fini.
    public static func nombre(_ saisie: String) -> Double? {
        guard let n = Double(saisie.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: ",", with: ".")), n.isFinite else { return nil }
        return n
    }

    private static func vide(_ q: FrmQuestion, _ v: FrmSaisie?) -> Bool {
        guard let v else { return true }
        if q.type == "prise_connaissance" { return !v.confirme }
        if choixUnique(q) || choixMultiple(q) { return v.options.isEmpty }
        return net(v.texte).isEmpty
    }

    private static func affiche(_ d: Double) -> String { d == d.rounded() ? String(Int64(d)) : String(d).replacingOccurrences(of: ".", with: ",") }

    /// Message d'erreur pour une réponse donnée ou manquante, `nil` si recevable. Une question facultative vide passe.
    public static func erreur(_ q: FrmQuestion, _ v: FrmSaisie?) -> String? {
        guard priseEnCharge(q) else { return nil }
        if vide(q, v) { return q.obligatoire ? "Réponse obligatoire." : nil }
        guard let s = v else { return nil }
        if texte.contains(q.type) {
            let plafond = q.longueurMax ?? (q.type == "texte_court" ? 200 : 4000)
            return net(s.texte).unicodeScalars.count > plafond ? "Réponse de \(plafond) caractères au plus." : nil
        }
        if numerique(q) {
            guard let n = nombre(s.texte) else { return "Un nombre est attendu." }
            if let m = q.minNombre, n < m { return "Au moins \(affiche(m))." }
            if let m = q.maxNombre, n > m { return "Au plus \(affiche(m))." }
            if q.type == "echelle", n != n.rounded() { return "Un nombre entier est attendu." }
            return nil
        }
        if q.type == "date" { return dateIso(s.texte) == nil ? "Date attendue, par exemple 25/12/2026." : nil }
        if q.type == "heure" { return heureIso(s.texte) == nil ? "Heure attendue, par exemple 8:30." : nil }
        if choixUnique(q) { return (s.options.count != 1 || !q.options.contains { $0.id == s.options.first }) ? "Choisissez une seule réponse." : nil }
        if choixMultiple(q) { return s.options.isSubset(of: Set(q.options.map(\.id))) ? nil : "Choix inconnu." }
        return nil
    }

    /// Erreurs des seules questions visibles, par identifiant. Vide : le formulaire peut partir.
    public static func erreurs(_ s: FrmStructure, _ saisies: [String: FrmSaisie]) -> [String: String] {
        var r: [String: String] = [:]
        for q in questionsVisibles(s, saisies) { if let e = erreur(q, saisies[q.id]) { r[q.id] = e } }
        return r
    }

    /// Questions obligatoires et visibles que l'appli ne sait pas afficher (grille, classement, accord) : l'envoi est refusé ici.
    /// Corriger remplace toute la réponse précédente : une réponse déjà donnée sur le web à une grille, un classement ou un
    /// accord (même facultatif) serait perdue ; dans ce cas la correction se fait sur le web.
    public static func aTerminerSurLeWeb(_ s: FrmStructure, _ saisies: [String: FrmSaisie], dejaRepondu: Bool = false) -> [FrmQuestion] {
        questionsVisibles(s, saisies).filter { !priseEnCharge($0) && !informationSeule($0) && ($0.obligatoire || dejaRepondu) }
    }

    /// Corps envoyé : seules les questions **visibles**, prises en charge et répondues.
    public static func corps(eleveId: String, _ s: FrmStructure, _ saisies: [String: FrmSaisie]) -> FrmReponseBody {
        let valeurs: [FrmValeurBody] = questionsVisibles(s, saisies).filter { priseEnCharge($0) && !vide($0, saisies[$0.id]) }.map { q in
            let v = saisies[q.id] ?? FrmSaisie()
            if q.type == "prise_connaissance" { return FrmValeurBody(questionId: q.id, confirme: true) }
            if choixUnique(q) || choixMultiple(q) { return FrmValeurBody(questionId: q.id, optionIds: q.options.map(\.id).filter { v.options.contains($0) }) }
            if numerique(q) { return FrmValeurBody(questionId: q.id, nombre: nombre(v.texte)) }
            if q.type == "date" { return FrmValeurBody(questionId: q.id, date: dateIso(v.texte)) }
            if q.type == "heure" { return FrmValeurBody(questionId: q.id, heure: heureIso(v.texte)) }
            return FrmValeurBody(questionId: q.id, texte: net(v.texte))
        }
        return FrmReponseBody(eleveId: eleveId, valeurs: valeurs)
    }

    /// Intention d'écriture : la même réponse au même formulaire pour le même élève rejoue la même clé.
    public static func intention(formulaireId: String, _ corps: FrmReponseBody) -> String {
        "frm:\(formulaireId):\(corps.eleveId):" + corps.valeurs.map {
            "\($0.questionId)=\($0.optionIds.joined(separator: ","))|\($0.texte ?? "")|\($0.nombre.map { String($0) } ?? "")|\($0.date ?? "")|\($0.heure ?? "")|\($0.confirme.map { String($0) } ?? "")"
        }.joined(separator: "\u{1F}")
    }

    /// Échéance lisible ; `nil` si absente ou inattendue.
    public static func libelleEcheance(_ echeance: String?) -> String? {
        guard let e = echeance, e.count >= 10 else { return nil }
        let p = e.prefix(10).split(separator: "-")
        guard p.count == 3, p[0].count == 4, let a = Int(p[0]), let m = Int(p[1]), let j = Int(p[2]), dateValide(j, m, a) else { return nil }
        return String(format: "À rendre avant le %02d/%02d/%d", j, m, a)
    }

    public static func libelleEtat(_ a: ARepondre) -> String {
        if a.anonyme { return a.dejaRepondu ? "Vous avez participé" : "Sondage anonyme : à remplir" }
        return a.dejaRepondu ? "Déjà répondu : vous pouvez corriger" : "À remplir"
    }

    public static func libelleRecu(_ r: FrmRecu) -> String {
        if r.anonyme { return "Merci, votre participation est enregistrée. Votre réponse n'est pas reliée à votre nom." }
        return r.remplaceUneReponse ? "Votre réponse a été remplacée." : "Votre réponse est enregistrée. Merci."
    }

    public static let noticeAnonyme = "Sondage anonyme : l'établissement ne peut pas relier votre réponse à votre nom. Vous ne pouvez participer qu'une fois. Un texte libre peut vous identifier : ne signez pas."

    /// Corps d'une participation anonyme : les mêmes valeurs, sans élève.
    public static func corpsAnonyme(_ corps: FrmReponseBody) -> FrmReponseAnonymeBody { FrmReponseAnonymeBody(valeurs: corps.valeurs) }
}

public extension ApiClient {
    func formulairesARepondre() async throws -> [ARepondre] { try await get("/frm/a-repondre") }

    func formulairePourRepondre(_ formulaireId: String, eleveId: String) async throws -> FrmStructure {
        try await get("/frm/\(seg(formulaireId))/eleves/\(seg(eleveId))")
    }

    /// `cle` : même clé pour la même réponse tant que l'issue est incertaine (voir `ClesIntention`).
    func repondreFormulaire(_ formulaireId: String, _ corps: FrmReponseBody, cle: String? = nil) async throws -> FrmRecu {
        try decoder(try await envoyer("POST", "/frm/\(seg(formulaireId))/repondre", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    /// Participation à un sondage anonyme : une seule fois, aucune clé d'intention (un second envoi est refusé par le serveur).
    func repondreFormulaireAnonyme(_ formulaireId: String, _ corps: FrmReponseAnonymeBody) async throws -> FrmRecu {
        let r: FrmRecuAnonyme = try decoder(try await envoyer("POST", "/frm/\(seg(formulaireId))/repondre-anonyme", corps: try Self.encodeur.encode(corps), cle: nil))
        return FrmRecu(soumissionId: "", anonyme: r.enregistre)
    }
}
