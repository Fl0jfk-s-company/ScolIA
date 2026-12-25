import Foundation

// Vie scolaire du jour (assiduité, socle 12, lots AS6 et AS14b-bis), miroir de `VieScolaireJour.kt`. Sources :
// `ent-db/src/assiduite_as6.rs` et `assiduite_tableau.rs`. Le serveur décide de tout (droits `appel.verifier`,
// `absences.lire`, `assiduite.alerter`, `assiduite.suivre`) : l'appli affiche, suit le classement du serveur (`rang`)
// et ne déduit aucun droit. Ces données ne passent jamais par le cache hors ligne.

/// Une ligne de la file du matin : une ligne par élève, ses autres raisons sont dans `raisons`.
public struct EntreeFile: Codable, Equatable, Identifiable, Sendable {
    public var id: String { cle }
    public let cle: String
    public let categorie: String
    public let raisons: [String]
    public let niveau: Int
    public let rang: Int
    public let eleveId: String?
    public let nom: String?
    public let prenom: String?
    public let classe: String?
    public let mineur: Bool?
    public let vigilance: Bool
    public let depuis: String?
    public let minutesDepuis: Int?
    public let nbSeances: Int?
    public let absenceId: String?
    public let alerteId: String?
    public let creneauId: String?
    public let classeSeance: String?
    public let intervenantUserId: String?
    public let detailCode: String?
    public let contactsJoints: Int
    public let contactsSansSucces: Int
    public let prisPar: String?
    public let prisJusqua: String?

    enum CodingKeys: String, CodingKey {
        case cle, categorie, raisons, niveau, rang, eleveId, nom, prenom, classe, mineur, vigilance, depuis, minutesDepuis
        case nbSeances, absenceId, alerteId, creneauId, classeSeance, intervenantUserId, detailCode
        case contactsJoints, contactsSansSucces, prisPar, prisJusqua
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        cle = try c.decode(String.self, forKey: .cle)
        categorie = try c.decode(String.self, forKey: .categorie)
        raisons = try c.decodeIfPresent([String].self, forKey: .raisons) ?? []
        niveau = try c.decodeIfPresent(Int.self, forKey: .niveau) ?? 9
        rang = try c.decodeIfPresent(Int.self, forKey: .rang) ?? 0
        eleveId = try c.decodeIfPresent(String.self, forKey: .eleveId)
        nom = try c.decodeIfPresent(String.self, forKey: .nom)
        prenom = try c.decodeIfPresent(String.self, forKey: .prenom)
        classe = try c.decodeIfPresent(String.self, forKey: .classe)
        mineur = try c.decodeIfPresent(Bool.self, forKey: .mineur)
        vigilance = try c.decodeIfPresent(Bool.self, forKey: .vigilance) ?? false
        depuis = try c.decodeIfPresent(String.self, forKey: .depuis)
        minutesDepuis = try c.decodeIfPresent(Int.self, forKey: .minutesDepuis)
        nbSeances = try c.decodeIfPresent(Int.self, forKey: .nbSeances)
        absenceId = try c.decodeIfPresent(String.self, forKey: .absenceId)
        alerteId = try c.decodeIfPresent(String.self, forKey: .alerteId)
        creneauId = try c.decodeIfPresent(String.self, forKey: .creneauId)
        classeSeance = try c.decodeIfPresent(String.self, forKey: .classeSeance)
        intervenantUserId = try c.decodeIfPresent(String.self, forKey: .intervenantUserId)
        detailCode = try c.decodeIfPresent(String.self, forKey: .detailCode)
        contactsJoints = try c.decodeIfPresent(Int.self, forKey: .contactsJoints) ?? 0
        contactsSansSucces = try c.decodeIfPresent(Int.self, forKey: .contactsSansSucces) ?? 0
        prisPar = try c.decodeIfPresent(String.self, forKey: .prisPar)
        prisJusqua = try c.decodeIfPresent(String.self, forKey: .prisJusqua)
    }

    public init(cle: String, categorie: String, raisons: [String] = [], niveau: Int = 9, rang: Int = 0, eleveId: String? = nil,
                nom: String? = nil, prenom: String? = nil, classe: String? = nil, mineur: Bool? = nil, vigilance: Bool = false,
                depuis: String? = nil, minutesDepuis: Int? = nil, nbSeances: Int? = nil, alerteId: String? = nil,
                classeSeance: String? = nil, contactsJoints: Int = 0, contactsSansSucces: Int = 0,
                prisPar: String? = nil, prisJusqua: String? = nil) {
        self.cle = cle; self.categorie = categorie; self.raisons = raisons; self.niveau = niveau; self.rang = rang
        self.eleveId = eleveId; self.nom = nom; self.prenom = prenom; self.classe = classe; self.mineur = mineur
        self.vigilance = vigilance; self.depuis = depuis; self.minutesDepuis = minutesDepuis; self.nbSeances = nbSeances
        self.absenceId = nil; self.alerteId = alerteId; self.creneauId = nil; self.classeSeance = classeSeance
        self.intervenantUserId = nil; self.detailCode = nil; self.contactsJoints = contactsJoints
        self.contactsSansSucces = contactsSansSucces; self.prisPar = prisPar; self.prisJusqua = prisJusqua
    }
}

/// `GET /assiduite/file-du-matin`. Les compteurs par catégorie sont recomptés depuis les entrées (la conversion
/// snake_case de `JSONDecoder` altérerait aussi les clés du dictionnaire).
public struct FileDuMatin: Codable, Equatable, Sendable {
    public let jour: String
    public let heureLocale: String
    public let entrees: [EntreeFile]
    /// Classes dont la personne est CPE référent ce jour-là ; vide : elle voit tout.
    public let mesClasses: [String]

    enum CodingKeys: String, CodingKey { case jour, heureLocale, entrees, mesClasses }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        jour = try c.decode(String.self, forKey: .jour)
        heureLocale = try c.decode(String.self, forKey: .heureLocale)
        entrees = try c.decodeIfPresent([EntreeFile].self, forKey: .entrees) ?? []
        mesClasses = try c.decodeIfPresent([String].self, forKey: .mesClasses) ?? []
    }

    public init(jour: String, heureLocale: String, entrees: [EntreeFile], mesClasses: [String] = []) {
        self.jour = jour; self.heureLocale = heureLocale; self.entrees = entrees; self.mesClasses = mesClasses
    }
}

/// `GET /assiduite/exclus-du-jour` : un élève exclu de cours dont l'arrivée à la vie scolaire n'est pas confirmée.
public struct ExcluDuJour: Codable, Equatable, Identifiable, Sendable {
    public var id: String { appelId + eleveId }
    public let appelId: String
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let classe: String?
    public let mineur: Bool
    public let depuis: String
    public let minutesDepuis: Int
    public let urgent: Bool
    public let creneauId: String?

    enum CodingKeys: String, CodingKey { case appelId, eleveId, nom, prenom, classe, mineur, depuis, minutesDepuis, urgent, creneauId }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        appelId = try c.decode(String.self, forKey: .appelId)
        eleveId = try c.decode(String.self, forKey: .eleveId)
        nom = try c.decode(String.self, forKey: .nom)
        prenom = try c.decode(String.self, forKey: .prenom)
        classe = try c.decodeIfPresent(String.self, forKey: .classe)
        mineur = try c.decodeIfPresent(Bool.self, forKey: .mineur) ?? true
        depuis = try c.decode(String.self, forKey: .depuis)
        minutesDepuis = try c.decodeIfPresent(Int.self, forKey: .minutesDepuis) ?? 0
        urgent = try c.decodeIfPresent(Bool.self, forKey: .urgent) ?? false
        creneauId = try c.decodeIfPresent(String.self, forKey: .creneauId)
    }

    public init(appelId: String, eleveId: String, nom: String, prenom: String, classe: String? = nil, mineur: Bool = true,
                depuis: String, minutesDepuis: Int = 0, urgent: Bool = false) {
        self.appelId = appelId; self.eleveId = eleveId; self.nom = nom; self.prenom = prenom; self.classe = classe
        self.mineur = mineur; self.depuis = depuis; self.minutesDepuis = minutesDepuis; self.urgent = urgent; self.creneauId = nil
    }
}

public struct ExclusDuJour: Codable, Equatable, Sendable {
    public let heureLocale: String
    public let exclus: [ExcluDuJour]

    enum CodingKeys: String, CodingKey { case heureLocale, exclus }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        heureLocale = try c.decode(String.self, forKey: .heureLocale)
        exclus = try c.decodeIfPresent([ExcluDuJour].self, forKey: .exclus) ?? []
    }
}

/// Réponse de « je prends » et de « traiter ».
public struct AlerteAsd: Codable, Equatable, Sendable {
    public let id: String
    public let eleveId: String
    public let kind: String
    public let jour: String
    public let statut: String
    public let prisPar: String?
    public let prisJusqua: String?
    public let clotureCode: String?
    public let creeLe: String
}

public struct ClotureAlerteBody: Encodable, Sendable { public let code: String }
public struct PrevenirBody: Encodable, Sendable { public let raisonCode: String }

/// Réponse de « prévenir maintenant » : rien n'est envoyé deux fois le même jour pour le même élève.
public struct ResultatPrevenir: Codable, Equatable, Sendable {
    public let id: String
    public let avisId: String
    public let dejaFait: Bool
    public let destinataires: Int
    public let sansDestinataire: Bool
    public let avisRetire: Bool

    enum CodingKeys: String, CodingKey { case id, avisId, dejaFait, destinataires, sansDestinataire, avisRetire }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        avisId = try c.decode(String.self, forKey: .avisId)
        dejaFait = try c.decodeIfPresent(Bool.self, forKey: .dejaFait) ?? false
        destinataires = try c.decodeIfPresent(Int.self, forKey: .destinataires) ?? 0
        sansDestinataire = try c.decodeIfPresent(Bool.self, forKey: .sansDestinataire) ?? false
        avisRetire = try c.decodeIfPresent(Bool.self, forKey: .avisRetire) ?? false
    }

    public init(id: String, avisId: String, dejaFait: Bool = false, destinataires: Int = 0, sansDestinataire: Bool = false, avisRetire: Bool = false) {
        self.id = id; self.avisId = avisId; self.dejaFait = dejaFait; self.destinataires = destinataires
        self.sansDestinataire = sansDestinataire; self.avisRetire = avisRetire
    }
}

public extension ApiClient {
    func fileDuMatin(jour: String? = nil) async throws -> FileDuMatin {
        try await get("/assiduite/file-du-matin" + (jour.map { "?jour=\(q($0))" } ?? ""))
    }

    func exclusDuJour() async throws -> ExclusDuJour { try await get("/assiduite/exclus-du-jour") }

    /// « Je prends » : verrou de quinze minutes ; réponse = l'alerte à jour.
    func prendreAlerte(_ alerteId: String, cle: String? = nil) async throws -> AlerteAsd {
        try decoder(try await envoyer("POST", "/assiduite/alertes/\(seg(alerteId))/prendre", corps: Data("{}".utf8), cle: cle))
    }

    func traiterAlerte(_ alerteId: String, code: String, cle: String? = nil) async throws -> AlerteAsd {
        try decoder(try await envoyer("POST", "/assiduite/alertes/\(seg(alerteId))/traiter",
                                      corps: try Self.encodeur.encode(ClotureAlerteBody(code: code)), cle: cle))
    }

    /// Envoie un avis à la famille tout de suite : **toujours après confirmation** de la personne.
    func prevenirMaintenant(_ eleveId: String, raisonCode: String, cle: String? = nil) async throws -> ResultatPrevenir {
        try decoder(try await envoyer("POST", "/assiduite/eleves/\(seg(eleveId))/prevenir-maintenant",
                                      corps: try Self.encodeur.encode(PrevenirBody(raisonCode: raisonCode)), cle: cle))
    }
}

/// Logique d'écran pure. Aucune règle métier : le serveur valide, classe et décide des droits.
public enum VieScolaireJour {
    /// Chemins de ce lot : aucune lecture ne doit passer par le cache hors ligne.
    public static let prefixeChemins = "/assiduite/"

    /// Issues qu'une personne peut donner à une alerte (« corrigé » est réservé au système).
    public static let clotures = ["localise", "arrive", "famille_jointe", "famille_deja_informee", "sans_suite", "fausse_alerte"]
    /// Raisons de « prévenir maintenant » (liste fermée du serveur).
    public static let raisonsPrevenir = ["fugue_suspectee", "eleve_en_danger", "absence_inexpliquee_grave", "demande_de_la_famille", "autre_urgence"]
    /// Catégories dans l'ordre de la file.
    public static let categories = ["urgence", "non_arrivee", "apres_presence", "non_jointe", "sans_nouvelles", "appel_non_fait", "incoherence"]

    public static let messageCoupure = "La connexion a échoué : le geste n'est peut-être pas passé. Actualisez la liste pour le vérifier, puis recommencez si besoin (il ne sera pas fait deux fois)."

    /// La file dans l'ordre du serveur (rang, puis niveau) ; `categorie` nil garde tout.
    /// File bornée aux classes du CPE référent : l'urgent et les lignes sans classe restent toujours visibles.
    public static func perimetre(_ f: FileDuMatin, toutEtablissement: Bool) -> FileDuMatin {
        if toutEtablissement || f.mesClasses.isEmpty { return f }
        let urgentes: Set<String> = ["urgence", "non_arrivee", "apres_presence"]
        let entrees = f.entrees.filter { e in
            if urgentes.contains(e.categorie) { return true }
            guard let c = e.classe ?? e.classeSeance else { return true }
            return f.mesClasses.contains(c)
        }
        return FileDuMatin(jour: f.jour, heureLocale: f.heureLocale, entrees: entrees, mesClasses: f.mesClasses)
    }

    public static func file(_ f: FileDuMatin, categorie: String? = nil) -> [EntreeFile] {
        f.entrees.filter { categorie == nil || $0.categorie == categorie }.sorted {
            if $0.rang != $1.rang { return $0.rang < $1.rang }
            if $0.niveau != $1.niveau { return $0.niveau < $1.niveau }
            return $0.cle < $1.cle
        }
    }

    public static func compteurs(_ f: FileDuMatin) -> [String: Int] {
        var r: [String: Int] = [:]
        for e in f.entrees { r[e.categorie, default: 0] += 1 }
        return r
    }

    public static func libelleCategorie(_ c: String) -> String {
        switch c {
        case "urgence": return "Urgences"
        case "non_arrivee": return "Exclus non arrivés"
        case "apres_presence": return "Absents après présence"
        case "non_jointe": return "Famille non jointe"
        case "sans_nouvelles": return "Sans nouvelles"
        case "appel_non_fait": return "Appels non faits"
        case "incoherence": return "Incohérences"
        default: return "Autre"
        }
    }

    public static func libelleRaison(_ r: String) -> String {
        switch r {
        case "urgence": return "Prévenir maintenant demandé"
        case "non_arrivee": return "Exclu de cours, pas arrivé"
        case "apres_presence": return "Absent après avoir été présent"
        case "non_jointe": return "Famille non jointe"
        case "sans_nouvelles": return "Sans nouvelles"
        case "appel_non_fait": return "Appel non fait"
        case "incoherence": return "Incohérence entre deux appels"
        default: return r
        }
    }

    public static func nomEleve(_ e: EntreeFile) -> String {
        let parts = [e.prenom, e.nom].compactMap { $0 }.filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
        if !parts.isEmpty { return parts.joined(separator: " ") }
        return (e.categorie == "appel_non_fait" || e.categorie == "incoherence") ? "Appel" : "Élève"
    }

    /// `Depuis 8 h 05 (25 min)` ; sans heure connue, texte vide.
    public static func depuis(_ heure: String?, _ minutes: Int?) -> String {
        guard let heure else { return "" }
        let h = Inclusion.heure(heure)
        if let m = minutes, m >= 0 { return "Depuis \(h) (\(m) min)" }
        return "Depuis \(h)"
    }

    /// Détail d'une ligne : classe, depuis quand, autres raisons, vigilance, contacts. Jamais de motif.
    public static func detail(_ e: EntreeFile) -> String {
        var parts: [String] = []
        if let c = (e.classe ?? e.classeSeance), !c.trimmingCharacters(in: .whitespaces).isEmpty { parts.append(c) }
        let d = depuis(e.depuis, e.minutesDepuis)
        if !d.isEmpty { parts.append(d) }
        if let n = e.nbSeances, n > 1 { parts.append("\(n) séances") }
        if e.mineur == true { parts.append("mineur") }
        if e.vigilance { parts.append("sous vigilance") }
        if e.contactsJoints + e.contactsSansSucces > 0 {
            parts.append("contacts : \(e.contactsJoints) joint(s), \(e.contactsSansSucces) sans succès")
        }
        let autres = e.raisons.filter { $0 != e.categorie }.map(libelleRaison)
        if !autres.isEmpty { parts.append("aussi : " + autres.joined(separator: ", ")) }
        return parts.joined(separator: " · ")
    }

    static func instant(_ iso: String?) -> Date? {
        guard var s = iso else { return nil }
        // Fraction de seconde de longueur quelconque (chrono en écrit 0, 3, 6 ou 9 chiffres) : retirée avant lecture.
        if let point = s.firstIndex(of: "."), let fin = s[point...].firstIndex(where: { !$0.isNumber && $0 != "." }) {
            s.removeSubrange(point..<fin)
        }
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime]
        return f.date(from: s)
    }

    /// Verrou « je prends » valide et tenu par un collègue.
    public static func prisParUnAutre(_ e: EntreeFile, monId: String, maintenant: Date = Date()) -> Bool {
        guard let par = e.prisPar, par != monId, let jusqua = instant(e.prisJusqua) else { return false }
        return jusqua > maintenant
    }

    public static func prisParMoi(_ e: EntreeFile, monId: String, maintenant: Date = Date()) -> Bool {
        guard e.prisPar == monId, let jusqua = instant(e.prisJusqua) else { return false }
        return jusqua > maintenant
    }

    /// « Je prends » : une alerte existe et personne ne la tient.
    public static func peutPrendre(_ e: EntreeFile, monId: String, maintenant: Date = Date()) -> Bool {
        e.alerteId != nil && !prisParUnAutre(e, monId: monId, maintenant: maintenant) && !prisParMoi(e, monId: monId, maintenant: maintenant)
    }

    /// « Clôturer » : une alerte existe et aucun collègue ne la tient (le serveur décide en dernier).
    public static func peutCloturer(_ e: EntreeFile, monId: String, maintenant: Date = Date()) -> Bool {
        e.alerteId != nil && !prisParUnAutre(e, monId: monId, maintenant: maintenant)
    }

    /// « Prévenir la famille maintenant » : une ligne d'élève, hors appel non fait ou incohérence.
    public static func peutPrevenir(_ e: EntreeFile) -> Bool {
        e.eleveId != nil && e.categorie != "appel_non_fait" && e.categorie != "incoherence"
    }

    public static func libelleCloture(_ code: String) -> String {
        switch code {
        case "localise": return "Élève localisé"
        case "arrive": return "Élève arrivé"
        case "famille_jointe": return "Famille jointe"
        case "famille_deja_informee": return "Famille déjà informée"
        case "sans_suite": return "Sans suite"
        case "fausse_alerte": return "Fausse alerte"
        case "corrige": return "Corrigé"
        default: return code
        }
    }

    public static func libelleRaisonPrevenir(_ code: String) -> String {
        switch code {
        case "fugue_suspectee": return "Fugue suspectée"
        case "eleve_en_danger": return "Élève en danger"
        case "absence_inexpliquee_grave": return "Absence inexpliquée grave"
        case "demande_de_la_famille": return "Demande de la famille"
        case "autre_urgence": return "Autre urgence"
        default: return code
        }
    }

    public static func messagePrevenir(_ r: ResultatPrevenir) -> String {
        if r.dejaFait { return "Déjà fait aujourd'hui pour cet élève : rien n'a été renvoyé." }
        if r.sansDestinataire { return "Aucun responsable joignable par l'application : appelez la famille, la ligne reste dans la file." }
        if r.destinataires == 1 { return "La famille est prévenue (1 destinataire)." }
        return "La famille est prévenue (\(r.destinataires) destinataires)."
    }

    public static func libelleExclu(_ x: ExcluDuJour) -> String { "\(x.prenom) \(x.nom)".trimmingCharacters(in: .whitespaces) }

    public static func detailExclu(_ x: ExcluDuJour) -> String {
        var parts: [String] = []
        if let c = x.classe, !c.trimmingCharacters(in: .whitespaces).isEmpty { parts.append(c) }
        parts.append("exclu à \(Inclusion.heure(x.depuis)) (\(x.minutesDepuis) min)")
        if x.mineur { parts.append("mineur") }
        if x.urgent { parts.append("urgent : toujours pas arrivé") }
        return parts.joined(separator: " · ")
    }

    // Intentions d'écriture (idempotence) : la même demande garde la même clé tant que l'issue est incertaine.
    public static func intentionPrendre(_ alerteId: String) -> String { "vs-prendre:\(alerteId)" }
    public static func intentionCloturer(_ alerteId: String, _ code: String) -> String { "vs-cloturer:\(alerteId):\(code)" }
    public static func intentionPrevenir(_ eleveId: String, _ raison: String) -> String { "vs-prevenir:\(eleveId):\(raison)" }
}
