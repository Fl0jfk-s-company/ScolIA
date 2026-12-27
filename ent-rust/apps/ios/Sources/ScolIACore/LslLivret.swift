import Foundation

// Livret scolaire du lycée (socle 23, lot B11), miroir mobile de `ent-api/src/lsl.rs` et `ent-types/src/lsl.rs`. Version « quotidienne » :
// le professeur rédige l'appréciation annuelle de ses cours (brouillon ou validée) ; l'élève et sa famille (élève mineur) lisent le livret et
// demandent une explication sur l'avis une fois visé. Le serveur juge tout (droit, portée, livret visé donc figé, une demande en attente à la
// fois) : le client n'affiche que ce qui est renvoyé. Tableur, engagements, visa et réponse aux explications : web. Données d'élèves : jamais
// de cache hors ligne (le serveur répond `no-store`), jamais dans les journaux.

public extension Module {
    static let lslLivret = Module(id: "lslLivret", titre: "Livret du lycée", ordre: 99, symbole: "text.book.closed")
}

/// `GET /lsl/mes-cours` : un élève d'un de mes cours et son appréciation annuelle.
public struct LslLivretAppreciation: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { eleveId }
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let classe: String
    public let texte: String?
    /// `brouillon` ou `validee` ; absent tant que rien n'est saisi.
    public let etat: String?
    /// 0 tant que rien n'est saisi ; à renvoyer à l'enregistrement (le serveur refuse une version périmée).
    public let version: Int

    public init(eleveId: String, nom: String, prenom: String, classe: String, texte: String? = nil, etat: String? = nil, version: Int = 0) {
        self.eleveId = eleveId; self.nom = nom; self.prenom = prenom; self.classe = classe
        self.texte = texte; self.etat = etat; self.version = version
    }
}

public struct LslLivretCours: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { coursId }
    public let coursId: String
    public let libelle: String
    public let eleves: [LslLivretAppreciation]

    public init(coursId: String, libelle: String, eleves: [LslLivretAppreciation]) {
        self.coursId = coursId; self.libelle = libelle; self.eleves = eleves
    }
}

/// `POST /lsl/appreciations` : tous les champs sont envoyés.
public struct LslLivretSaisieBody: Encodable, Equatable, Sendable {
    public let coursId: String
    public let eleveId: String
    public let texte: String
    public let valider: Bool
    public let version: Int
    public init(coursId: String, eleveId: String, texte: String, valider: Bool, version: Int) {
        self.coursId = coursId; self.eleveId = eleveId; self.texte = texte; self.valider = valider; self.version = version
    }
}

public struct LslLivretDemande: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let message: String
    public let demandeeLe: String
    public let reponse: String?

    public init(id: String, message: String, demandeeLe: String, reponse: String? = nil) {
        self.id = id; self.message = message; self.demandeeLe = demandeeLe; self.reponse = reponse
    }
}

/// `GET /lsl/moi` : le livret de l'élève (ou de chaque enfant mineur d'une famille).
public struct LslLivretMoi: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { eleveId }
    public let eleveId: String
    public let nom: String
    public let prenom: String
    /// Code de l'avis ; absent tant que l'avis n'est pas visé.
    public let avis: String?
    public let viseLe: String?
    public let engagements: [String]
    public let demandes: [LslLivretDemande]

    public init(eleveId: String, nom: String, prenom: String, avis: String? = nil, viseLe: String? = nil, engagements: [String] = [], demandes: [LslLivretDemande] = []) {
        self.eleveId = eleveId; self.nom = nom; self.prenom = prenom; self.avis = avis; self.viseLe = viseLe
        self.engagements = engagements; self.demandes = demandes
    }
}

/// `POST /lsl/eleves/{id}/explications` : le message de la famille ou de l'élève (3 à 800 caractères).
public struct LslLivretTexteBody: Encodable, Equatable, Sendable {
    public let texte: String
    public init(texte: String) { self.texte = texte }
}

public extension ApiClient {
    func lslMesCours() async throws -> [LslLivretCours] { try await get("/lsl/mes-cours") }

    /// Réponse `{}` (200) : seule l'issue compte ; `cle` rejouée par l'appelant en cas de doute.
    func lslEnregistrerAppreciation(_ corps: LslLivretSaisieBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/lsl/appreciations", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    func lslMoi() async throws -> [LslLivretMoi] { try await get("/lsl/moi") }

    func lslDemanderExplication(_ eleveId: String, _ corps: LslLivretTexteBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/lsl/eleves/\(seg(eleveId))/explications", corps: try Self.encodeur.encode(corps), cle: cle)
    }
}

/// Logique d'écran pure du livret du lycée. Aucune règle métier : le serveur valide.
public enum LslLivret {
    /// Professeur qui rédige les appréciations annuelles (droit `lsl.saisir`) ; élève et famille (le serveur ne rend un livret que pour un élève
    /// de première ou de terminale, et pour la famille tant que l'élève est mineur). Sans ce droit ni ce profil : rien.
    public static let declaration = DeclarationModule(.lslLivret) { c in
        switch c.profil {
        case .eleve, .famille: return true
        case .personnel: return c.a(LslLivret.actionSaisir)
        }
    }

    public static let actionSaisir = "lsl.saisir"
    public static let texteMax = 600
    public static let messageMin = 3
    public static let messageMax = 800

    public static let indisponible = "Information non disponible."
    public static let aucunLivret = "Aucun livret à afficher. Le livret scolaire du lycée ne concerne que la première et la terminale."
    public static let appreciationEnregistree = "Appréciation enregistrée."
    public static let appreciationValidee = "Appréciation validée."
    public static let demandeEnvoyee = "Votre demande est transmise à l'établissement. Vous verrez la réponse ici."
    /// Après une erreur de transport l'issue est incertaine : on invite à vérifier avant de recommencer.
    public static let messageCoupure = "La connexion a échoué : l'envoi n'est peut-être pas parti. Rouvrez l'écran pour le vérifier avant de recommencer."

    /// Libellés fixés par l'arrêté (`libelle_avis` côté serveur) ; un code inconnu est rendu tel quel.
    public static func libelleAvis(_ code: String) -> String {
        switch code {
        case "tres_favorable": return "Très favorable"
        case "favorable": return "Favorable"
        case "doit_faire_ses_preuves": return "Doit faire ses preuves"
        default: return code
        }
    }

    public static func libelleEtat(_ etat: String?) -> String {
        switch etat {
        case "brouillon": return "Brouillon"
        case "validee": return "Validée"
        case nil: return "Pas encore rédigée"
        default: return etat ?? ""
        }
    }

    public static func nomComplet(prenom: String, nom: String) -> String { "\(prenom) \(nom)" }

    /// Classe et état de l'appréciation (le numéro de version reste technique).
    public static func resume(_ e: LslLivretAppreciation) -> String { "\(e.classe) — \(libelleEtat(e.etat))" }

    /// Nombre d'appréciations restant à valider dans le cours (aucune, ou en brouillon).
    public static func restantes(_ c: LslLivretCours) -> Int { c.eleves.filter { $0.etat != "validee" }.count }

    /// Longueur comptée comme le serveur : texte rogné, en caractères Unicode (pas en signes affichés).
    public static func longueur(_ texte: String) -> Int { texte.trimmingCharacters(in: .whitespacesAndNewlines).unicodeScalars.count }

    /// `nil` : recevable. Le serveur compte les caractères du texte rogné (1 à 600).
    public static func erreurAppreciation(_ texte: String) -> String? {
        let n = longueur(texte)
        if n == 0 { return "Rédigez l'appréciation." }
        if n > texteMax { return "L'appréciation ne doit pas dépasser \(texteMax) caractères." }
        return nil
    }

    /// `nil` : recevable (3 à 800 caractères, comme le serveur).
    public static func erreurMessage(_ texte: String) -> String? {
        let n = longueur(texte)
        if n < messageMin { return "Écrivez votre question (au moins \(messageMin) caractères)." }
        if n > messageMax { return "Le message ne doit pas dépasser \(messageMax) caractères." }
        return nil
    }

    /// La version est celle lue : le serveur refuse l'enregistrement si l'appréciation a changé entre-temps.
    public static func corpsAppreciation(coursId: String, eleve: LslLivretAppreciation, texte: String, valider: Bool) -> LslLivretSaisieBody {
        LslLivretSaisieBody(coursId: coursId, eleveId: eleve.eleveId, texte: texte.trimmingCharacters(in: .whitespacesAndNewlines), valider: valider, version: eleve.version)
    }

    public static func corpsMessage(_ texte: String) -> LslLivretTexteBody {
        LslLivretTexteBody(texte: texte.trimmingCharacters(in: .whitespacesAndNewlines))
    }

    /// Piste d'affichage seulement (le serveur reste juge, 409 sinon) : une demande se fait quand l'avis est visé et qu'aucune demande
    /// précédente n'attend sa réponse.
    public static func peutDemander(_ m: LslLivretMoi) -> Bool { m.avis != nil && !m.demandes.contains { $0.reponse == nil } }

    public static func libelleDemande(_ d: LslLivretDemande) -> String { d.reponse == nil ? "En attente de réponse" : "Réponse reçue" }

    public static func intentionAppreciation(_ c: LslLivretSaisieBody) -> String {
        "lsl-appreciation:\(c.coursId)\u{1F}\(c.eleveId)\u{1F}\(c.version)\u{1F}\(c.valider)\u{1F}\(c.texte)"
    }

    public static func intentionDemande(_ eleveId: String, _ c: LslLivretTexteBody) -> String { "lsl-explication:\(eleveId)\u{1F}\(c.texte)" }
}
