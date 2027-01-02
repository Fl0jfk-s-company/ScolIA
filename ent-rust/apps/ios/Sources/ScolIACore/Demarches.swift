import Foundation

/// Mes démarches (dossiers d'admission) et pointage aux portes ouvertes, miroir de `Demarches.kt`.
public extension Module {
    static let demarches = Module(id: "mes_demarches", titre: "Mes démarches", ordre: 291, symbole: "doc.text")
    static let portesOuvertes = Module(id: "portes_ouvertes", titre: "Portes ouvertes", ordre: 292, symbole: "qrcode.viewfinder")
}

public struct JetonDemarche: Decodable, Sendable {
    public let jeton: String
}

public struct ResumeDemarche: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let nature: String?
    public let statut: String?
    public let eleveNom: String?
    public let elevePrenom: String?
    public let niveauDemande: String?
    public let reference: String?
}

public struct EspaceDemarches: Decodable, Equatable, Sendable {
    public let dossiers: [ResumeDemarche]
}

public struct PropositionPlace: Decodable, Equatable, Sendable {
    public let statut: String?
    public let repondreAvant: String?
}

public struct ConditionDemarche: Decodable, Equatable, Sendable {
    public let libelle: String
    public let remplie: Bool
}

public struct DecisionDemarche: Decodable, Equatable, Sendable {
    public let publiee: Bool
    public let sens: String?
    public let offre: String?
    public let motifCommunique: String?
    public let reserve: String?
    public let positionAttente: Int?
    public let proposition: PropositionPlace?
    public let conditions: [ConditionDemarche]?
    public let actions: [String]?
}

public struct ContratDemarche: Decodable, Equatable, Sendable {
    public let texte: String
    public let empreinte: String
    public let signeLe: String?
    public let signataireNom: String?
}

public struct CorpsReponsePlace: Encodable, Sendable {
    public let reponse: String
}

public struct CorpsSignatureContrat: Encodable, Sendable {
    public let nom: String
    public let empreinte: String
    public let accepte: Bool
    public init(nom: String, empreinte: String, accepte: Bool) {
        self.nom = nom; self.empreinte = empreinte; self.accepte = accepte
    }
}

public struct DetailDemarche: Sendable {
    public let decision: DecisionDemarche
    public let contrat: ContratDemarche?
    public let pieces: [PieceADeposer]
}

public enum Demarches {
    public static let declaration = DeclarationModule(.demarches) { c in c.profil == .famille }

    /// Les réinscriptions ont leur propre écran.
    public static func admissions(_ e: EspaceDemarches) -> [ResumeDemarche] { e.dossiers.filter { $0.nature == "admission" } }

    public static func titre(_ d: ResumeDemarche) -> String {
        [d.elevePrenom, d.eleveNom].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " ")
    }

    public static func libelleStatut(_ statut: String) -> String {
        switch statut {
        case "deposee": return "Demande déposée"
        case "en_instruction": return "À l'étude"
        case "incomplet": return "Dossier à compléter"
        case "liste_attente": return "Sur liste d'attente"
        case "admis": return "Admis"
        case "refusee": return "Non admis"
        case "validee": return "Inscription validée"
        case "retiree", "desiste": return "Demande retirée"
        default: return "En cours"
        }
    }

    public static func detail(_ d: ResumeDemarche) -> String {
        [libelleStatut(d.statut ?? ""), d.niveauDemande, d.reference].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")
    }

    public static func libelleSens(_ sens: String?) -> String {
        switch sens {
        case "admis"?, "admis_sous_reserve"?: return "Votre enfant est admis"
        case "liste_attente"?: return "Votre demande est sur liste d'attente"
        case "refus"?, "refuse"?: return "Votre demande n'est pas retenue"
        default: return "Décision de l'établissement"
        }
    }

    public static func peutRepondre(_ d: DecisionDemarche) -> Bool { d.actions?.contains("repondre") ?? false }

    public static func erreurSignature(nom: String, accepte: Bool) -> String? {
        if nom.trimmingCharacters(in: .whitespacesAndNewlines).count < 3 { return "Écrivez votre nom et votre prénom." }
        if !accepte { return "Cochez la case d'acceptation du contrat." }
        return nil
    }
}

public enum AccueilPortesOuvertes {
    public static let declaration = DeclarationModule(.portesOuvertes) { c in
        c.profil == .personnel && (c.aEtablissement("inscriptions.gerer") || c.aEtablissement("accueil.visiteurs"))
    }

    public static let codeInconnu = "Ce n'est pas un code de visite des portes ouvertes."

    /// L'identifiant de visite lu dans un code, ou `nil` si ce n'est pas un code de visite.
    public static func visite(_ code: String) -> String? {
        let c = code.trimmingCharacters(in: .whitespacesAndNewlines)
        guard c.hasPrefix("ENT-PO:") else { return nil }
        let id = String(c.dropFirst("ENT-PO:".count))
        return UUID(uuidString: id) == nil ? nil : id
    }
}

public extension ApiClient {
    /// Ouvre l'espace des démarches avec la session courante : le jeton rendu accompagne les requêtes suivantes.
    func ouvrirDemarches() async throws -> String {
        let j: JetonDemarche = try decoder(try await envoyer("POST", "/preinscription/session", corps: nil))
        return j.jeton
    }

    private func demarche(_ methode: String, _ chemin: String, _ jeton: String, corps: Data? = nil, cle: String? = nil) async throws -> Data {
        try await envoyer(methode, chemin, corps: corps, cle: cle, supplement: ["x-preinscription": jeton])
    }

    func mesDemarches(_ jeton: String) async throws -> EspaceDemarches {
        try decoder(try await demarche("GET", "/preinscription/moi", jeton))
    }

    func detailDemarche(_ jeton: String, id: String) async throws -> DetailDemarche {
        let base = "/preinscription/dossiers/\(seg(id))"
        let decision: DecisionDemarche = try decoder(try await demarche("GET", "\(base)/decision", jeton))
        let brut = try await demarche("GET", "\(base)/contrat", jeton)
        let texte = String(data: brut, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        var contrat: ContratDemarche?
        if !texte.isEmpty && texte != "null" { contrat = try decoder(brut) }
        let pieces: [PieceADeposer] = try decoder(try await demarche("GET", "\(base)/pieces-attendues", jeton))
        return DetailDemarche(decision: decision, contrat: contrat, pieces: pieces)
    }

    func repondrePlace(_ jeton: String, id: String, reponse: String, cle: String? = nil) async throws {
        _ = try await demarche("POST", "/preinscription/dossiers/\(seg(id))/proposition/repondre", jeton,
                               corps: try Self.encodeur.encode(CorpsReponsePlace(reponse: reponse)), cle: cle)
    }

    func signerContrat(_ jeton: String, id: String, _ corps: CorpsSignatureContrat, cle: String? = nil) async throws {
        _ = try await demarche("POST", "/preinscription/dossiers/\(seg(id))/contrat/signer", jeton,
                               corps: try Self.encodeur.encode(corps), cle: cle)
    }

    func deposerPieceDemarche(_ jeton: String, id: String, code: String, _ corps: DepotFichiers, cle: String? = nil) async throws {
        _ = try await demarche("POST", "/preinscription/dossiers/\(seg(id))/pieces/\(seg(code))/fichiers", jeton,
                               corps: try Self.encodeur.encode(corps), cle: cle)
    }

    func pointerVisiteur(_ visite: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/portes-ouvertes/gestion/visites/\(seg(visite))/venu", corps: nil, cle: cle)
    }
}
