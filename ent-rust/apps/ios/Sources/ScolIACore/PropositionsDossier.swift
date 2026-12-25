import Foundation

// Informations de mon enfant : proposer une correction du dossier (socle 2, lot E5 ; ELV-18), miroir de `PropositionsDossier.kt`.
// Routes `GET /eleves/{id}/propositions/champs`, `GET`/`POST /eleves/{id}/propositions`, `POST /eleves/propositions/{id}/retrait`.
// Une proposition, jamais une modification directe : le secrétariat décide. Seuls les champs sans pièce se proposent ici. Jamais en cache.

public struct ChampSignalable: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { code }
    public let code: String
    public let libelle: String
    public let pieceRequise: Bool
    public let sensible: Bool
    enum CodingKeys: String, CodingKey { case code, libelle, pieceRequise, sensible }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        code = try c.decode(String.self, forKey: .code)
        libelle = try c.decode(String.self, forKey: .libelle)
        pieceRequise = try c.decodeIfPresent(Bool.self, forKey: .pieceRequise) ?? false
        sensible = try c.decodeIfPresent(Bool.self, forKey: .sensible) ?? false
    }
    public init(code: String, libelle: String, pieceRequise: Bool = false, sensible: Bool = false) {
        self.code = code; self.libelle = libelle; self.pieceRequise = pieceRequise; self.sensible = sensible
    }
}

/// Valeur JSON libre d'un champ (texte, liste de prénoms…).
public enum ValeurJson: Codable, Equatable, Sendable {
    case texte(String)
    case liste([String])
    case autre

    public init(from d: Decoder) throws {
        let c = try d.singleValueContainer()
        if let s = try? c.decode(String.self) { self = .texte(s) }
        else if let l = try? c.decode([String].self) { self = .liste(l) }
        else { self = .autre }
    }

    public func encode(to e: Encoder) throws {
        var c = e.singleValueContainer()
        switch self {
        case .texte(let s): try c.encode(s)
        case .liste(let l): try c.encode(l)
        case .autre: try c.encodeNil()
        }
    }
}

public struct ChampProposition: Decodable, Equatable, Sendable {
    public let champ: String
    public let propose: ValeurJson
    public let decision: String?
    enum CodingKeys: String, CodingKey { case champ, propose, decision }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        champ = try c.decode(String.self, forKey: .champ)
        propose = (try? c.decode(ValeurJson.self, forKey: .propose)) ?? .autre
        decision = try c.decodeIfPresent(String.self, forKey: .decision)
    }
}

public struct PropositionDossier: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let statut: String
    public let commentaire: String?
    public let decisionCode: String?
    public let decisionMotif: String?
    public let creeLe: String
    public let champs: [ChampProposition]
    enum CodingKeys: String, CodingKey { case id, statut, commentaire, decisionCode, decisionMotif, creeLe, champs }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        statut = try c.decode(String.self, forKey: .statut)
        commentaire = try c.decodeIfPresent(String.self, forKey: .commentaire)
        decisionCode = try c.decodeIfPresent(String.self, forKey: .decisionCode)
        decisionMotif = try c.decodeIfPresent(String.self, forKey: .decisionMotif)
        creeLe = try c.decodeIfPresent(String.self, forKey: .creeLe) ?? ""
        champs = try c.decodeIfPresent([ChampProposition].self, forKey: .champs) ?? []
    }
}

public struct ResultatDepotProposition: Decodable, Equatable, Sendable {
    public let enAttente: PropositionDossier?
    public let appliqueeAuto: PropositionDossier?
    enum CodingKeys: String, CodingKey { case enAttente, appliqueeAuto }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        enAttente = try c.decodeIfPresent(PropositionDossier.self, forKey: .enAttente)
        appliqueeAuto = try c.decodeIfPresent(PropositionDossier.self, forKey: .appliqueeAuto)
    }
    public init(enAttente: PropositionDossier? = nil, appliqueeAuto: PropositionDossier? = nil) { self.enAttente = enAttente; self.appliqueeAuto = appliqueeAuto }
}

public struct DepotPropositionCorps: Encodable, Equatable, Sendable {
    public let champs: [String: ValeurJson]
    public let commentaire: String?
}

public extension ApiClient {
    func champsSignalables(_ eleveId: String) async throws -> [ChampSignalable] { try await get("/eleves/\(seg(eleveId))/propositions/champs") }

    func mesPropositionsDossier(_ eleveId: String) async throws -> [PropositionDossier] { try await get("/eleves/\(seg(eleveId))/propositions") }

    func proposerCorrection(_ eleveId: String, _ corps: DepotPropositionCorps, cle: String? = nil) async throws -> ResultatDepotProposition {
        try decoder(try await envoyer("POST", "/eleves/\(seg(eleveId))/propositions", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func retirerProposition(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/eleves/propositions/\(seg(id))/retrait", corps: nil, cle: cle)
    }
}

public extension Module {
    static let propositionsDossier = Module(id: "propositionsDossier", titre: "Corriger le dossier de mon enfant", ordre: 159, symbole: "pencil.circle")
}

public enum PropositionsDossier {
    /// Famille et élève ; le serveur refuse l'élève mineur et juge le lien.
    public static let declaration = DeclarationModule(.propositionsDossier) { $0.profil == .famille || $0.profil == .eleve }

    public static let valeurMax = 200
    public static let commentaireMax = 500
    public static let aucunChamp = "Aucune information ne peut être corrigée depuis l'appli pour le moment. Le secrétariat peut vous renseigner."
    public static let aucuneDemande = "Aucune demande de correction."
    public static let mention = "Vous proposez une correction : le secrétariat la vérifie avant de modifier le dossier. Les corrections d'état civil exigent une pièce justificative, à déposer sur le web."
    public static let refus = "Cette correction ne peut pas être proposée ici."
    public static let retrait = "Demande retirée."

    /// Seuls les champs sans pièce se proposent ici : jamais une action qui échouerait.
    public static func demandables(_ l: [ChampSignalable]) -> [ChampSignalable] {
        l.filter { !$0.pieceRequise }.sorted { $0.libelle.lowercased() < $1.libelle.lowercased() }
    }

    public enum Forme: Equatable, Sendable { case texte, date, email, tel, sexe, prenoms }

    public static func forme(_ code: String) -> Forme {
        switch code {
        case "date_naissance": return .date
        case "email_eleve": return .email
        case "mobile_eleve": return .tel
        case "sexe": return .sexe
        case "prenoms": return .prenoms
        default: return .texte
        }
    }

    public static func aide(_ code: String) -> String? {
        switch forme(code) {
        case .prenoms: return "Tous les prénoms, séparés par des virgules, le prénom usuel en premier."
        case .date: return "Au format AAAA-MM-JJ, par exemple 2012-09-30."
        case .sexe: return "M ou F, comme à l'état civil."
        default: return nil
        }
    }

    static func dateValide(_ s: String) -> Bool {
        let p = s.split(separator: "-", omittingEmptySubsequences: false)
        guard p.count == 3, p[0].count == 4, p[1].count == 2, p[2].count == 2,
              let a = Int(p[0]), let m = Int(p[1]), let j = Int(p[2]) else { return false }
        let bissextile = (a % 4 == 0 && a % 100 != 0) || a % 400 == 0
        let max: Int
        switch m {
        case 2: max = bissextile ? 29 : 28
        case 4, 6, 9, 11: max = 30
        case 1...12: max = 31
        default: return false
        }
        return (1...max).contains(j)
    }

    /// Valeur JSON à envoyer pour un champ, ou le message à afficher (miroir de l'écran web).
    public static func valeur(_ code: String, _ saisie: String) -> (valeur: ValeurJson?, erreur: String?) {
        let s = saisie.trimmingCharacters(in: .whitespacesAndNewlines)
        if s.isEmpty { return (nil, "Indiquez la nouvelle valeur.") }
        if s.unicodeScalars.count > valeurMax { return (nil, "La valeur ne peut pas dépasser \(valeurMax) caractères.") }
        switch forme(code) {
        case .date:
            if dateValide(s) { return (ValeurJson.texte(s), nil) }
            return (nil, "Indiquez une date valide (AAAA-MM-JJ).")
        case .sexe:
            if s == "M" || s == "F" { return (ValeurJson.texte(s), nil) }
            return (nil, "Choisissez « Masculin » ou « Féminin ».")
        case .prenoms:
            let l = s.split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
            if l.isEmpty { return (nil, "Indiquez au moins un prénom.") }
            return (ValeurJson.liste(l), nil)
        default:
            return (ValeurJson.texte(s), nil)
        }
    }

    public static func commentaire(_ s: String) -> String? {
        let t = String(s.replacingOccurrences(of: "\r\n", with: "\n").trimmingCharacters(in: .whitespacesAndNewlines).prefix(commentaireMax))
        return t.isEmpty ? nil : t
    }

    public static func corps(_ code: String, _ v: ValeurJson, _ commentaire: String) -> DepotPropositionCorps {
        DepotPropositionCorps(champs: [code: v], commentaire: Self.commentaire(commentaire))
    }

    public static func libelleStatut(_ s: String) -> String {
        switch s {
        case "en_attente": return "En attente de décision"
        case "acceptee": return "Acceptée"
        case "acceptee_partiellement": return "Acceptée en partie"
        case "refusee": return "Refusée"
        case "appliquee_auto": return "Prise en compte"
        case "expiree": return "Expirée"
        case "obsolete": return "Retirée ou remplacée"
        default: return "Statut inconnu"
        }
    }

    public static func libelleMotif(_ code: String?) -> String? {
        switch code {
        case "a_corriger_dans_la_source": return "Cette information est gérée par une source officielle : elle doit y être corrigée."
        case "piece_insuffisante": return "La pièce justificative est insuffisante."
        case "valeur_incorrecte": return "La valeur proposée n'a pas pu être retenue."
        case "deja_traite": return "Cette demande a déjà été traitée."
        case "hors_perimetre": return "Cette demande ne relève pas de la fiche de l'élève."
        case "autre": return "Voir la précision du secrétariat."
        case "retiree": return "Vous avez retiré cette demande."
        case "remplacee": return "Remplacée par une demande plus récente."
        case "expiree": return "Expirée sans décision."
        default: return nil
        }
    }

    /// Valeur proposée, lisible : texte tel quel, prénoms joints par une virgule.
    public static func valeurTexte(_ v: ValeurJson) -> String {
        switch v {
        case .texte(let s): return s
        case .liste(let l): return l.joined(separator: ", ")
        case .autre: return "—"
        }
    }

    public static func titre(_ p: PropositionDossier, _ libelles: [String: String]) -> String {
        let t = p.champs.map { libelles[$0.champ] ?? $0.champ }.joined(separator: ", ")
        return t.isEmpty ? "Demande" : t
    }

    public static func detail(_ p: PropositionDossier) -> String {
        var l = [libelleStatut(p.statut)]
        if let c = p.champs.first { l.append("valeur proposée : \(valeurTexte(c.propose))") }
        return l.joined(separator: " · ")
    }

    public static func precision(_ p: PropositionDossier) -> String? {
        let t = [libelleMotif(p.decisionCode), p.decisionMotif.flatMap { $0.isEmpty ? nil : $0 }].compactMap { $0 }.joined(separator: " ")
        return t.isEmpty ? nil : t
    }

    public static func retirable(_ p: PropositionDossier) -> Bool { p.statut == "en_attente" }

    /// Les demandes en attente d'abord, puis les plus récentes.
    public static func trier(_ l: [PropositionDossier]) -> [PropositionDossier] {
        l.sorted { a, b in
            if (a.statut == "en_attente") != (b.statut == "en_attente") { return a.statut == "en_attente" }
            if a.creeLe != b.creeLe { return a.creeLe > b.creeLe }
            return a.id < b.id
        }
    }

    public static func messageDepot(_ r: ResultatDepotProposition) -> String {
        if r.appliqueeAuto != nil { return "Votre demande a été prise en compte." }
        if r.enAttente != nil { return "Votre demande est transmise au secrétariat. Vous verrez sa décision ici." }
        return "Votre demande n'a rien changé : la fiche contient déjà cette valeur."
    }

    public static func famille(_ eleveId: String) -> String { "propose-dossier:\(eleveId):" }

    public static func intention(_ eleveId: String, _ c: DepotPropositionCorps) -> String {
        famille(eleveId) + c.champs.sorted { $0.key < $1.key }.map { "\($0.key)=\(valeurTexte($0.value))" }.joined(separator: "|") + "\u{1F}" + (c.commentaire ?? "")
    }

    public static func intentionRetrait(_ id: String) -> String { "retrait-proposition:\(id)" }
}
