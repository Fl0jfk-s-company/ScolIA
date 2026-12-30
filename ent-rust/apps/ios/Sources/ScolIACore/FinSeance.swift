import Foundation

// Fin de séance du cahier de textes, côté professeur (socle 20, lot C11 ; MQ-111, MB6b), miroir de `FinSeance.kt`.
// Sources : `ent-types/src/cahier.rs`, `ent-api/src/cahier.rs` (`GET /cahier/seances`, `PUT /cahier/seances/{id}/contenu`,
// `POST /cahier/travaux`), `ent-db/src/cahier.rs` (plafonds : contenu 8000, ressources 4000, titre 200, consigne 8000, durée
// 1 à 600 minutes, échéance jamais dans le passé ni avant la séance). Le serveur juge les droits, la cible et la charge.
// Restent sur le web : travail à rendre en ligne (date limite, formats), pièces jointes, variantes, visa.

/// Contenu déjà renseigné d'une séance. Les pièces jointes ne sont pas lues (elles se gèrent sur le web).
public struct SeanceContenu: Decodable, Equatable, Sendable {
    public let id: String
    public let seanceId: String
    public let auteur: String
    public let contenu: String
    public let ressources: String
    public let version: Int
    public let updatedAt: String
    public init(id: String, seanceId: String, auteur: String = "", contenu: String = "", ressources: String = "", version: Int = 1, updatedAt: String = "") {
        self.id = id; self.seanceId = seanceId; self.auteur = auteur; self.contenu = contenu; self.ressources = ressources
        self.version = version; self.updatedAt = updatedAt
    }
    enum CodingKeys: String, CodingKey { case id, seanceId, auteur, contenu, ressources, version, updatedAt }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        seanceId = try c.decode(String.self, forKey: .seanceId)
        auteur = try c.decodeIfPresent(String.self, forKey: .auteur) ?? ""
        contenu = try c.decodeIfPresent(String.self, forKey: .contenu) ?? ""
        ressources = try c.decodeIfPresent(String.self, forKey: .ressources) ?? ""
        version = try c.decodeIfPresent(Int.self, forKey: .version) ?? 1
        updatedAt = try c.decodeIfPresent(String.self, forKey: .updatedAt) ?? ""
    }
}

/// `GET /cahier/seances` : une séance datée du professeur. `statut` : `prevue`, `annulee`… (texte du serveur).
public struct SeanceCahier: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { seanceId }
    public let seanceId: String
    public let jour: String
    public let heureDebut: String
    public let heureFin: String
    public let classeId: String?
    public let classe: String
    public let matiereLibelle: String
    public let statut: String
    public let contenu: SeanceContenu?
    public let nbTravaux: Int
    public init(seanceId: String, jour: String, heureDebut: String = "", heureFin: String = "", classeId: String? = nil, classe: String = "", matiereLibelle: String = "", statut: String = "", contenu: SeanceContenu? = nil, nbTravaux: Int = 0) {
        self.seanceId = seanceId; self.jour = jour; self.heureDebut = heureDebut; self.heureFin = heureFin; self.classeId = classeId
        self.classe = classe; self.matiereLibelle = matiereLibelle; self.statut = statut; self.contenu = contenu; self.nbTravaux = nbTravaux
    }
    enum CodingKeys: String, CodingKey { case seanceId, jour, heureDebut, heureFin, classeId, classe, matiereLibelle, statut, contenu, nbTravaux }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        seanceId = try c.decode(String.self, forKey: .seanceId)
        jour = try c.decode(String.self, forKey: .jour)
        heureDebut = try c.decodeIfPresent(String.self, forKey: .heureDebut) ?? ""
        heureFin = try c.decodeIfPresent(String.self, forKey: .heureFin) ?? ""
        classeId = try c.decodeIfPresent(String.self, forKey: .classeId)
        classe = try c.decodeIfPresent(String.self, forKey: .classe) ?? ""
        matiereLibelle = try c.decodeIfPresent(String.self, forKey: .matiereLibelle) ?? ""
        statut = try c.decodeIfPresent(String.self, forKey: .statut) ?? ""
        contenu = try c.decodeIfPresent(SeanceContenu.self, forKey: .contenu)
        nbTravaux = try c.decodeIfPresent(Int.self, forKey: .nbTravaux) ?? 0
    }
}

/// Corps de `PUT /cahier/seances/{id}/contenu`.
public struct ContenuSeanceBody: Encodable, Equatable, Sendable {
    public let contenu: String
    public let ressources: String
}

/// Corps de `POST /cahier/travaux` : le travail est rattaché à la séance (la cible et la matière en sont déduites).
public struct NouveauTravailBody: Encodable, Equatable, Sendable {
    public let seanceId: String
    public let typeTravail: String
    public let titre: String
    public let consigne: String
    public let pourLe: String
    public let dureeEstimeeMin: Int?
}

public struct TravailDonne: Decodable, Equatable, Sendable {
    public let id: String
    public let cible: String
    public let matiereLibelle: String
    public let typeTravail: String
    public let titre: String
    public let consigne: String
    public let donneLe: String
    public let pourLe: String
    public let dureeEstimeeMin: Int?
    enum CodingKeys: String, CodingKey { case id, cible, matiereLibelle, typeTravail, titre, consigne, donneLe, pourLe, dureeEstimeeMin }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        cible = try c.decodeIfPresent(String.self, forKey: .cible) ?? ""
        matiereLibelle = try c.decodeIfPresent(String.self, forKey: .matiereLibelle) ?? ""
        typeTravail = try c.decodeIfPresent(String.self, forKey: .typeTravail) ?? "a_faire"
        titre = try c.decode(String.self, forKey: .titre)
        consigne = try c.decodeIfPresent(String.self, forKey: .consigne) ?? ""
        donneLe = try c.decodeIfPresent(String.self, forKey: .donneLe) ?? ""
        pourLe = try c.decodeIfPresent(String.self, forKey: .pourLe) ?? ""
        dureeEstimeeMin = try c.decodeIfPresent(Int.self, forKey: .dureeEstimeeMin)
    }
}

/// Charge de travail du jour d'échéance pour la classe, calculée **avec** le travail qui vient d'être donné.
public struct ChargeJour: Decodable, Equatable, Sendable {
    public let jour: String
    public let minutes: Int
    public let nbTravaux: Int
    public let nbControles: Int
    public let surcharge: Bool
    public init(jour: String, minutes: Int = 0, nbTravaux: Int = 0, nbControles: Int = 0, surcharge: Bool = false) {
        self.jour = jour; self.minutes = minutes; self.nbTravaux = nbTravaux; self.nbControles = nbControles; self.surcharge = surcharge
    }
    enum CodingKeys: String, CodingKey { case jour, minutes, nbTravaux, nbControles, surcharge }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        jour = try c.decode(String.self, forKey: .jour)
        minutes = try c.decodeIfPresent(Int.self, forKey: .minutes) ?? 0
        nbTravaux = try c.decodeIfPresent(Int.self, forKey: .nbTravaux) ?? 0
        nbControles = try c.decodeIfPresent(Int.self, forKey: .nbControles) ?? 0
        surcharge = try c.decodeIfPresent(Bool.self, forKey: .surcharge) ?? false
    }
}

/// `GET /cahier/charge` : seuls les totaux du jour servent ici.
public struct ChargeClasse: Decodable, Equatable, Sendable {
    public let jours: [ChargeJour]
}

/// Réponse de `POST /cahier/travaux` (201).
public struct TravailCree: Decodable, Equatable, Sendable {
    public let travail: TravailDonne
    public let charge: ChargeJour
}

/// Saisie du formulaire « travail à donner » : tout en texte, l'écran n'a pas à connaître les types du serveur.
public struct SaisieTravail: Equatable, Sendable {
    public var type: String
    public var titre: String
    public var consigne: String
    public var pourLe: String
    public var duree: String
    public init(type: String = FinSeance.aFaire, titre: String = "", consigne: String = "", pourLe: String = "", duree: String = "") {
        self.type = type; self.titre = titre; self.consigne = consigne; self.pourLe = pourLe; self.duree = duree
    }
}

/// Logique d'écran pure (testée sans interface). Le serveur valide tout de nouveau et reste la référence.
public enum FinSeance {
    public static let aFaire = "a_faire"
    public static let controle = "controle"

    /// Plafonds du serveur (`ent-db/src/cahier.rs`).
    public static let maxContenu = 8000
    public static let maxRessources = 4000
    public static let maxTitre = 200
    public static let maxConsigne = 8000

    /// Le cahier touche à la vie privée des élèves : jamais de lecture ni d'écriture en cache hors ligne.
    public static let prefixeChemins = "/cahier/"

    public static let messageCoupure = "La connexion a échoué : l'envoi n'est peut-être pas parti. Renvoyez sans rien modifier (rien ne sera enregistré deux fois) ou rouvrez la séance pour vérifier."
    public static let resultatContenu = "Le contenu de la séance est enregistré."

    public static func net(_ s: String) -> String {
        s.replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\r", with: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private static func longueur(_ s: String) -> Int { s.unicodeScalars.count }

    /// Types proposés sur mobile : le travail à rendre en ligne (date limite, formats) se prépare sur le web.
    public struct TypeTravail: Identifiable, Equatable, Sendable {
        public let code: String
        public let libelle: String
        public var id: String { code }
    }
    public static let types: [TypeTravail] = [TypeTravail(code: aFaire, libelle: "À faire"), TypeTravail(code: controle, libelle: "Contrôle annoncé")]

    public static func libelleType(_ code: String) -> String {
        switch code {
        case aFaire: return "À faire"
        case controle: return "Contrôle annoncé"
        case "a_rendre": return "À rendre en ligne"
        default: return code
        }
    }

    /// `08:00:00` → `08h00` ; une valeur inattendue est rendue telle quelle.
    public static func heure(_ h: String) -> String {
        let p = h.trimmingCharacters(in: .whitespaces).split(separator: ":", omittingEmptySubsequences: false)
        guard (p.count == 2 || p.count == 3), p[0].count == 2, p[1].count == 2, p.allSatisfy({ $0.allSatisfy(\.isASCII) && $0.allSatisfy(\.isNumber) }) else { return h }
        return "\(p[0])h\(p[1])"
    }

    public static func creneau(_ s: SeanceCahier) -> String { "\(heure(s.heureDebut)) – \(heure(s.heureFin))" }
    public static func annulee(_ s: SeanceCahier) -> Bool { s.statut == "annulee" }
    /// Le serveur refuse toute saisie sur une séance annulée.
    public static func saisissable(_ s: SeanceCahier) -> Bool { !annulee(s) }

    public static func titreSeance(_ s: SeanceCahier) -> String {
        let t = [s.classe, s.matiereLibelle].filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }.joined(separator: " · ")
        return t.isEmpty ? "Séance" : t
    }

    public static func libelleTravaux(_ n: Int) -> String { n <= 1 ? "\(n) travail donné" : "\(n) travaux donnés" }

    /// Ligne d'état : ce qui reste à faire, dit simplement.
    public static func etat(_ s: SeanceCahier) -> String {
        if annulee(s) { return "Séance annulée" }
        if s.contenu == nil && s.nbTravaux == 0 { return "À renseigner" }
        if s.contenu == nil { return "Contenu à renseigner · \(libelleTravaux(s.nbTravaux))" }
        if s.nbTravaux == 0 { return "Contenu renseigné · aucun travail donné" }
        return "Contenu renseigné · \(libelleTravaux(s.nbTravaux))"
    }

    /// Séances qui attendent encore leur contenu (pastille).
    public static func aRenseigner(_ l: [SeanceCahier]) -> Int { l.filter { saisissable($0) && $0.contenu == nil }.count }

    /// Journée : séances triées par heure, annulées en dernier.
    public static func ordonner(_ l: [SeanceCahier]) -> [SeanceCahier] {
        l.sorted { a, b in
            if annulee(a) != annulee(b) { return !annulee(a) }
            if a.jour != b.jour { return a.jour < b.jour }
            return a.heureDebut < b.heureDebut
        }
    }

    /// `jj/mm/aaaa` lisible ; `aaaa-mm-jj` rendu tel quel s'il est illisible.
    public static func jourLisible(_ iso: String) -> String {
        let p = iso.prefix(10).split(separator: "-")
        guard p.count == 3, p[0].count == 4, p[1].count == 2, p[2].count == 2 else { return iso }
        return "\(p[2])/\(p[1])/\(p[0])"
    }

    // MARK: Contenu

    public static func erreurContenu(_ contenu: String, _ ressources: String) -> String? {
        let c = net(contenu)
        if c.isEmpty { return "Dites ce qui a été fait en classe." }
        if longueur(c) > maxContenu { return "Contenu de \(maxContenu) caractères au plus." }
        if longueur(net(ressources)) > maxRessources { return "Ressources de \(maxRessources) caractères au plus." }
        return nil
    }

    /// Rien à envoyer si le texte est identique à celui déjà enregistré.
    public static func modifie(_ s: SeanceCahier, _ contenu: String, _ ressources: String) -> Bool {
        net(contenu) != net(s.contenu?.contenu ?? "") || net(ressources) != net(s.contenu?.ressources ?? "")
    }

    public static func corpsContenu(_ contenu: String, _ ressources: String) -> ContenuSeanceBody {
        ContenuSeanceBody(contenu: net(contenu), ressources: net(ressources))
    }

    // MARK: Travail à donner

    private static func jourIso(_ iso: String) -> (Int, Int, Int)? {
        let p = iso.prefix(10).split(separator: "-").compactMap { Int($0) }
        return p.count == 3 ? (p[0], p[1], p[2]) : nil
    }

    /// Message d'erreur de la saisie, `nil` si elle peut partir. `aujourdhui` au format `aaaa-mm-jj`.
    public static func erreurTravail(_ t: SaisieTravail, aujourdhui: String, jourSeance: String) -> String? {
        let titre = net(t.titre)
        if titre.isEmpty { return "Donnez un titre au travail." }
        if longueur(titre) > maxTitre { return "Titre de \(maxTitre) caractères au plus." }
        let consigne = net(t.consigne)
        if consigne.isEmpty { return "Écrivez la consigne." }
        if longueur(consigne) > maxConsigne { return "Consigne de \(maxConsigne) caractères au plus." }
        if !types.contains(where: { $0.code == t.type }) { return "Choisissez le type de travail." }
        guard let pour = Formulaires.dateIso(t.pourLe) else { return "Date attendue pour le travail, par exemple 25/12/2026." }
        if pour < String(aujourdhui.prefix(10)) { return "L'échéance ne peut pas être dans le passé." }
        if jourIso(jourSeance) != nil && pour < String(jourSeance.prefix(10)) { return "L'échéance ne peut pas précéder la séance." }
        let d = t.duree.trimmingCharacters(in: .whitespaces)
        if !d.isEmpty {
            guard d.allSatisfy(\.isASCII), d.allSatisfy(\.isNumber), let n = Int(d) else { return "Durée en minutes attendue (nombre entier)." }
            if !(1...600).contains(n) { return "Durée de 1 à 600 minutes." }
        }
        return nil
    }

    public static func corpsTravail(seanceId: String, _ t: SaisieTravail) -> NouveauTravailBody {
        NouveauTravailBody(
            seanceId: seanceId, typeTravail: t.type, titre: net(t.titre), consigne: net(t.consigne),
            pourLe: Formulaires.dateIso(t.pourLe) ?? t.pourLe,
            dureeEstimeeMin: Int(t.duree.trimmingCharacters(in: .whitespaces))
        )
    }

    /// Même séance, même travail : même clé tant que l'issue est incertaine (aucun doublon dans le cahier).
    public static func intentionTravail(_ c: NouveauTravailBody) -> String {
        "cahier-travail:\(c.seanceId):\(c.typeTravail):\(c.pourLe):\(c.dureeEstimeeMin.map(String.init) ?? ""):\(c.titre)\u{1F}\(c.consigne)"
    }

    public static func intentionContenu(_ seanceId: String, _ c: ContenuSeanceBody) -> String {
        "cahier-contenu:\(seanceId):\(c.contenu)\u{1F}\(c.ressources)"
    }

    /// Message après l'envoi du travail : la charge de la classe à l'échéance, avec l'alerte de surcharge du serveur.
    public static func libelleCharge(_ c: ChargeJour) -> String {
        let travaux = c.nbTravaux > 1 ? "travaux" : "travail"
        let controles = c.nbControles > 0 ? ", \(c.nbControles) contrôle\(c.nbControles > 1 ? "s" : "")" : ""
        let base = "Le \(jourLisible(c.jour)) : \(c.minutes) min de travail, \(c.nbTravaux) \(travaux)\(controles)"
        return c.surcharge ? "\(base). Cette journée est chargée pour la classe : pensez à déplacer l'échéance." : "\(base)."
    }

    /// Avant l'envoi : ce que la classe a déjà ce jour-là.
    public static func libelleDejaPrevu(_ c: ChargeJour?) -> String {
        guard let c, c.nbTravaux > 0 || c.nbControles > 0 else { return "Rien n'est encore prévu pour la classe ce jour-là." }
        return "Déjà prévu. \(libelleCharge(c))"
    }

    public static func libelleResultatTravail(_ r: TravailCree) -> String {
        "« \(r.travail.titre) » est ajouté au cahier de textes de \(r.travail.cible.isEmpty ? "la classe" : r.travail.cible)."
    }
}

public extension ApiClient {
    /// Les séances du professeur d'un jour. Le serveur ne rend que celles dont le compte est titulaire ou remplaçant.
    func seancesCahier(jour: String) async throws -> [SeanceCahier] {
        try await get("/cahier/seances?du=\(seg(jour))&au=\(seg(jour))")
    }

    /// `cle` : même clé pour le même contenu tant que l'issue est incertaine (voir `ClesIntention`).
    func renseignerSeance(_ seanceId: String, _ corps: ContenuSeanceBody, cle: String? = nil) async throws -> SeanceContenu {
        try decoder(try await envoyer("PUT", "/cahier/seances/\(seg(seanceId))/contenu", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    /// Charge de la classe le jour d'échéance, avant de donner le travail.
    func chargeClasse(classeId: String, jour: String) async throws -> ChargeJour? {
        let r: ChargeClasse = try await get("/cahier/charge?classe_id=\(seg(classeId))&du=\(seg(jour))&au=\(seg(jour))")
        return r.jours.first { $0.jour == jour }
    }

    func donnerTravail(_ corps: NouveauTravailBody, cle: String? = nil) async throws -> TravailCree {
        try decoder(try await envoyer("POST", "/cahier/travaux", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}

// MARK: - Module (registre)

extension Module {
    /// Cahier de textes du professeur (socle 20, C11) : contenu de la séance et travail donné, en fin de cours.
    public static let finSeance = Module(id: "finSeance", titre: "Fin de séance", ordre: 195, symbole: "square.and.pencil")
}

extension DeclarationModule {
    /// Le professeur renseigne ce qui a été fait et le travail donné ; le serveur juge la séance.
    public static let finSeance = DeclarationModule(.finSeance) { $0.profil == .personnel && $0.enseigne && $0.a("cahier.ecrire") }
}
