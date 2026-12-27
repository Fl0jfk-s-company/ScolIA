import Foundation

// CDI, comptoir : carte, prêt, retour, prolongation, exemplaire au scanner (socle 45, lot BIB9), miroir de `CdiComptoir.kt`.
// Personnel qui a le droit `cdi.preter`. Le serveur décide de tout (maximum, retard, exemplaire réservé, catégorie) ; la
// dérogation exige un motif (R-CDI7). Le jeton de la carte (secret, R-CDI9) voyage dans le corps d'un POST, jamais dans une
// URL, ne se garde qu'en mémoire le temps du passage et n'est jamais journalisé. Aucune liste nominative de retardataires
// (R-CDI4). Rien n'est gardé hors ligne (préfixe `/cdi/`). Catalogage, cartes et séries de classe : web (D-003).

/// Identité minimale au comptoir (R-CDI21) : nom, prénom, catégorie et comptes. Rien d'autre.
public struct EmprunteurCdi: Decodable, Equatable, Sendable {
    public let personneId: String
    public let nom: String
    public let prenom: String?
    public let categorie: String
    public let maxDocuments: Int
    public let enCours: Int64
    public let enRetard: Int64

    enum CodingKeys: String, CodingKey { case personneId, nom, prenom, categorie, maxDocuments, enCours, enRetard }

    public init(personneId: String, nom: String, prenom: String? = nil, categorie: String = "", maxDocuments: Int = 0, enCours: Int64 = 0, enRetard: Int64 = 0) {
        self.personneId = personneId; self.nom = nom; self.prenom = prenom; self.categorie = categorie
        self.maxDocuments = maxDocuments; self.enCours = enCours; self.enRetard = enRetard
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        personneId = try c.decode(String.self, forKey: .personneId)
        nom = try c.decode(String.self, forKey: .nom)
        prenom = try c.decodeIfPresent(String.self, forKey: .prenom)
        categorie = try c.decodeIfPresent(String.self, forKey: .categorie) ?? ""
        maxDocuments = try c.decodeIfPresent(Int.self, forKey: .maxDocuments) ?? 0
        enCours = try c.decodeIfPresent(Int64.self, forKey: .enCours) ?? 0
        enRetard = try c.decodeIfPresent(Int64.self, forKey: .enRetard) ?? 0
    }
}

/// Un prêt en cours de l'emprunteur identifié (avec le titre : comptoir seulement).
public struct PretComptoirCdi: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let exemplaireId: String
    public let codeBarres: String
    public let titre: String?
    public let ouvertLe: String
    /// Date `AAAA-MM-JJ`.
    public let echeance: String
    public let prolongations: Int
    public let enRetard: Bool

    enum CodingKeys: String, CodingKey { case id, exemplaireId, codeBarres, titre, ouvertLe, echeance, prolongations, enRetard }

    public init(id: String, exemplaireId: String = "", codeBarres: String = "", titre: String? = nil, ouvertLe: String = "", echeance: String, prolongations: Int = 0, enRetard: Bool = false) {
        self.id = id; self.exemplaireId = exemplaireId; self.codeBarres = codeBarres; self.titre = titre
        self.ouvertLe = ouvertLe; self.echeance = echeance; self.prolongations = prolongations; self.enRetard = enRetard
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        exemplaireId = try c.decodeIfPresent(String.self, forKey: .exemplaireId) ?? ""
        codeBarres = try c.decodeIfPresent(String.self, forKey: .codeBarres) ?? ""
        titre = try c.decodeIfPresent(String.self, forKey: .titre)
        ouvertLe = try c.decodeIfPresent(String.self, forKey: .ouvertLe) ?? ""
        echeance = try c.decode(String.self, forKey: .echeance)
        prolongations = try c.decodeIfPresent(Int.self, forKey: .prolongations) ?? 0
        enRetard = try c.decodeIfPresent(Bool.self, forKey: .enRetard) ?? false
    }
}

/// `GET /cdi/exemplaires/par-code/{code}` : un exemplaire lu au scanner.
public struct ExemplaireCdi: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let noticeId: String?
    public let titre: String?
    public let codeBarres: String
    public let cote: String?
    public let localisation: String
    public let etat: String
    /// `disponible`, `en_pret`, `reserve`, `exclu_pret`, `en_reparation`, `perdu`, `retire`.
    public let statut: String

    enum CodingKeys: String, CodingKey { case id, noticeId, titre, codeBarres, cote, localisation, etat, statut }

    public init(id: String, noticeId: String? = nil, titre: String? = nil, codeBarres: String = "", cote: String? = nil, localisation: String = "", etat: String = "", statut: String) {
        self.id = id; self.noticeId = noticeId; self.titre = titre; self.codeBarres = codeBarres; self.cote = cote
        self.localisation = localisation; self.etat = etat; self.statut = statut
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        noticeId = try c.decodeIfPresent(String.self, forKey: .noticeId)
        titre = try c.decodeIfPresent(String.self, forKey: .titre)
        codeBarres = try c.decodeIfPresent(String.self, forKey: .codeBarres) ?? ""
        cote = try c.decodeIfPresent(String.self, forKey: .cote)
        localisation = try c.decodeIfPresent(String.self, forKey: .localisation) ?? ""
        etat = try c.decodeIfPresent(String.self, forKey: .etat) ?? ""
        statut = try c.decode(String.self, forKey: .statut)
    }
}

struct JetonCdiBody: Encodable { let jeton: String }

public struct OuvrirPretCdiBody: Encodable, Equatable, Sendable {
    public let jeton: String
    public let codeBarres: String
    public let derogationMotif: String?

    public init(jeton: String, codeBarres: String, derogationMotif: String? = nil) {
        self.jeton = jeton; self.codeBarres = codeBarres; self.derogationMotif = derogationMotif
    }
}

struct RetourCdiBody: Encodable { let codeBarres: String }

/// Réponse d'un retour : `rendu`, ou `anomalie` (l'exemplaire n'était pas prêté : consigné, jamais bloquant).
public struct ResultatRetourCdi: Decodable, Equatable, Sendable {
    public let resultat: String
    public let exemplaireId: String
    public let pretId: String?
    public let enRetard: Bool

    enum CodingKeys: String, CodingKey { case resultat, exemplaireId, pretId, enRetard }

    public init(resultat: String, exemplaireId: String = "", pretId: String? = nil, enRetard: Bool = false) {
        self.resultat = resultat; self.exemplaireId = exemplaireId; self.pretId = pretId; self.enRetard = enRetard
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        resultat = try c.decode(String.self, forKey: .resultat)
        exemplaireId = try c.decodeIfPresent(String.self, forKey: .exemplaireId) ?? ""
        pretId = try c.decodeIfPresent(String.self, forKey: .pretId)
        enRetard = try c.decodeIfPresent(Bool.self, forKey: .enRetard) ?? false
    }
}

/// Ce que contient un code lu (caméra) ou saisi. Le jeton d'une carte ne s'affiche jamais, même en débogage.
public enum CodeCdi: Equatable, CustomStringConvertible, CustomDebugStringConvertible, Sendable {
    /// Jeton de la carte d'un emprunteur (64 caractères hexadécimaux).
    case carte(String)
    /// Code-barres d'un exemplaire.
    case exemplaire(String)

    public var description: String {
        switch self {
        case .carte: return "carte(…)"
        case .exemplaire(let c): return "exemplaire(\(c))"
        }
    }

    public var debugDescription: String { description }
}

public extension Module {
    static let cdiComptoir = Module(id: "cdiComptoir", titre: "Comptoir du CDI", ordre: 260, symbole: "books.vertical")
}

public extension ApiClient {
    func emprunteurCdi(_ jeton: String) async throws -> EmprunteurCdi {
        try decoder(try await envoyer("POST", "/cdi/comptoir/emprunteur", corps: try Self.encodeur.encode(JetonCdiBody(jeton: jeton))))
    }

    func pretsEnCoursCdi(_ jeton: String) async throws -> [PretComptoirCdi] {
        try decoder(try await envoyer("POST", "/cdi/comptoir/prets-en-cours", corps: try Self.encodeur.encode(JetonCdiBody(jeton: jeton))))
    }

    func exemplaireParCodeCdi(_ code: String) async throws -> ExemplaireCdi { try await get("/cdi/exemplaires/par-code/\(seg(code))") }

    func ouvrirPretCdi(_ corps: OuvrirPretCdiBody, cle: String? = nil) async throws -> PretComptoirCdi {
        try decoder(try await envoyer("POST", "/cdi/prets", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func retourCdi(_ codeBarres: String, cle: String? = nil) async throws -> ResultatRetourCdi {
        try decoder(try await envoyer("POST", "/cdi/retours", corps: try Self.encodeur.encode(RetourCdiBody(codeBarres: codeBarres)), cle: cle))
    }

    func prolongerPretComptoirCdi(_ pretId: String, cle: String? = nil) async throws -> PretComptoirCdi {
        try decoder(try await envoyer("POST", "/cdi/prets/\(seg(pretId))/prolongation", corps: Data("{}".utf8), cle: cle))
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum ComptoirCdi {
    public static let prefixeChemins = "/cdi/"

    public static let declaration = DeclarationModule(.cdiComptoir) { c in
        c.profil == .personnel && c.a("cdi.preter")
    }

    private static func estHex64(_ t: String) -> Bool {
        t.count == 64 && t.allSatisfy { $0.isHexDigit && $0.isASCII }
    }

    /// Un code lu est soit le jeton d'une carte (64 caractères hexadécimaux), soit un code-barres d'exemplaire. `nil` : rien d'exploitable.
    public static func classer(_ lu: String) -> CodeCdi? {
        let t = lu.trimmingCharacters(in: .whitespacesAndNewlines)
        if t.isEmpty || t.count > 128 { return nil }
        let interdit = t.contains { ch in
            ch.isWhitespace || ch.isNewline || ch.unicodeScalars.contains { s in s.properties.generalCategory == .control }
        }
        if interdit { return nil }
        return estHex64(t) ? .carte(t.lowercased()) : .exemplaire(t)
    }

    /// Motif de dérogation : 3 à 300 caractères sur une ligne (règle du serveur), sinon `nil` et le bouton reste inactif.
    public static func motifDerogation(_ saisie: String) -> String? {
        let t = saisie.trimmingCharacters(in: .whitespacesAndNewlines)
        guard (3...300).contains(t.count), !t.contains("\n"), !t.contains("\r") else { return nil }
        return t
    }

    public static func nomComplet(_ e: EmprunteurCdi) -> String {
        [e.prenom.flatMap { $0.isEmpty ? nil : $0 }, e.nom].compactMap { $0 }.joined(separator: " ")
    }

    public static func libelleCategorie(_ c: String) -> String {
        switch c {
        case "eleve_college": return "Élève de collège"
        case "eleve_lycee": return "Élève de lycée"
        case "eleve_interne": return "Élève interne"
        case "personnel": return "Personnel"
        case "intervenant": return "Intervenant"
        default: return c
        }
    }

    /// « 2 documents sur 5, dont 1 en retard ».
    public static func libelleComptes(_ e: EmprunteurCdi) -> String {
        let base = "\(e.enCours) document\(e.enCours > 1 ? "s" : "") sur \(e.maxDocuments)"
        return e.enRetard > 0 ? "\(base), dont \(e.enRetard) en retard" : base
    }

    public static func jour(_ iso: String) -> String {
        iso.count >= 10 ? "\(iso.dropFirst(8).prefix(2))/\(iso.dropFirst(5).prefix(2))/\(iso.prefix(4))" : iso
    }

    public static func libellePret(_ p: PretComptoirCdi) -> String {
        let t = (p.titre.flatMap { $0.isEmpty ? nil : $0 }) ?? "Document \(p.codeBarres)".trimmingCharacters(in: .whitespaces)
        return t + (p.enRetard ? " (en retard)" : "")
    }

    public static func libelleEcheance(_ p: PretComptoirCdi) -> String {
        "à rendre le \(jour(p.echeance))" + (p.prolongations > 0 ? " · prolongé \(p.prolongations) fois" : "")
    }

    /// Les prêts en retard d'abord, puis par échéance.
    public static func pretsTries(_ l: [PretComptoirCdi]) -> [PretComptoirCdi] {
        l.sorted { a, b in a.enRetard != b.enRetard ? a.enRetard : a.echeance < b.echeance }
    }

    public static func libelleStatut(_ s: String) -> String {
        switch s {
        case "disponible": return "Disponible"
        case "en_pret": return "Prêté"
        case "reserve": return "Mis de côté pour une réservation"
        case "exclu_pret": return "Consultation sur place"
        case "en_reparation": return "En réparation"
        case "perdu": return "Déclaré perdu"
        case "retire": return "Sorti de l'inventaire"
        default: return s
        }
    }

    public static func libelleExemplaire(_ e: ExemplaireCdi) -> String {
        (e.titre.flatMap { $0.isEmpty ? nil : $0 }) ?? "Document \(e.codeBarres)".trimmingCharacters(in: .whitespaces)
    }

    public static func libelleRetour(_ r: ResultatRetourCdi) -> String {
        if r.resultat == "anomalie" { return "Cet exemplaire n'était pas prêté : le retour est consigné pour vérification." }
        return r.enRetard ? "Retour enregistré (rendu en retard)." : "Retour enregistré."
    }

    /// Un refus 409 de prêt (retard, maximum atteint) se déroge avec un motif ; les autres refus (exemplaire prêté, perdu…) non.
    public static func derogationPossible(_ e: Error) -> Bool {
        let message: String
        switch e as? ErreurApi {
        case .refus(409, let m)?: message = m
        case .codee(409, let c)? where c.code != "idempotence.en_cours": message = c.message
        default: return false
        }
        return message.contains("déroger") || message.contains("derogation") || message.contains("dérogation")
    }

    /// ISBN-13 (EAN 978/979, clé vérifiée) contenu dans un code lu ou saisi, sinon `nil`.
    public static func isbn13(_ lu: String) -> String? {
        let t = lu.trimmingCharacters(in: .whitespacesAndNewlines).replacingOccurrences(of: "-", with: "").replacingOccurrences(of: " ", with: "")
        guard t.count == 13, t.allSatisfy({ $0.isASCII && $0.isNumber }), t.hasPrefix("978") || t.hasPrefix("979") else { return nil }
        let somme = t.enumerated().reduce(0) { acc, c in acc + (c.element.wholeNumberValue ?? 0) * (c.offset % 2 == 0 ? 1 : 3) }
        return somme % 10 == 0 ? t : nil
    }

    public static func intentionPret(_ personneId: String, _ code: String) -> String { "cdi-pret:\(personneId):\(code)" }

    public static func intentionRetour(_ code: String) -> String { "cdi-retour:\(code)" }

    public static func intentionProlongation(_ pretId: String) -> String { "cdi-prolonge-comptoir:\(pretId)" }
}
