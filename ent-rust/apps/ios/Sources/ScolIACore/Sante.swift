import Foundation

// Santé (socle 34, lots S2a, S3a, S3b ; mobile S11 : infirmerie et PAI), miroir de `Sante.kt`.
// Sources : `ent-db/src/sante_s2.rs` (`FileInfirmerie`, `MouvementVue`, `Arrivee`, `Issue`) et `sante_s3.rs` (`PaiVue`,
// `LigneRegistre`). Le serveur décide de tout. Ces données sont de la santé : **jamais en cache hors ligne**, jamais dans
// les journaux, aucune copie locale d'un document du cabinet (`34_SANTE.md` §21). Le registre ne porte ni motif ni soin
// (N-1) : le mobile n'en affiche ni n'en saisit.

public struct FermetureInfirmerie: Decodable, Equatable, Sendable {
    public let id: String
    public let debut: String
    public let finPrevue: String?
    public let motif: String

    enum CodingKeys: String, CodingKey { case id, debut, finPrevue, motif }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        debut = try c.decode(String.self, forKey: .debut)
        finPrevue = try c.decodeIfPresent(String.self, forKey: .finPrevue)
        motif = try c.decodeIfPresent(String.self, forKey: .motif) ?? ""
    }

    public init(id: String, debut: String, finPrevue: String? = nil, motif: String = "") {
        self.id = id; self.debut = debut; self.finPrevue = finPrevue; self.motif = motif
    }
}

/// `GET /sante/infirmerie/etat` (et dans la file) : ouverte ou fermée, sans donnée de santé.
public struct EtatInfirmerie: Decodable, Equatable, Sendable {
    public let ouverte: Bool
    /// `fermeture` ou `sans_soignant`.
    public let cause: String?
    public let fermeture: FermetureInfirmerie?
    public let consigne: String?

    public init(ouverte: Bool, cause: String? = nil, fermeture: FermetureInfirmerie? = nil, consigne: String? = nil) {
        self.ouverte = ouverte; self.cause = cause; self.fermeture = fermeture; self.consigne = consigne
    }
}

/// Un mouvement à l'infirmerie : aucun motif, aucun soin.
public struct MouvementInfirmerie: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let eleveNom: String
    public let classe: String?
    public let origine: String
    public let urgent: Bool
    public let envoyeLe: String?
    public let arriveeLe: String?
    public let reposJusqua: String?
    public let issue: String?
    public let confidentiel: Bool
    public let aValider: Bool
    public let annule: Bool

    enum CodingKeys: String, CodingKey {
        case id, eleveId, eleveNom, classe, origine, urgent, envoyeLe, arriveeLe, reposJusqua, issue, confidentiel, aValider, annule
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        eleveId = try c.decode(String.self, forKey: .eleveId)
        eleveNom = try c.decode(String.self, forKey: .eleveNom)
        classe = try c.decodeIfPresent(String.self, forKey: .classe)
        origine = try c.decodeIfPresent(String.self, forKey: .origine) ?? ""
        urgent = try c.decodeIfPresent(Bool.self, forKey: .urgent) ?? false
        envoyeLe = try c.decodeIfPresent(String.self, forKey: .envoyeLe)
        arriveeLe = try c.decodeIfPresent(String.self, forKey: .arriveeLe)
        reposJusqua = try c.decodeIfPresent(String.self, forKey: .reposJusqua)
        issue = try c.decodeIfPresent(String.self, forKey: .issue)
        confidentiel = try c.decodeIfPresent(Bool.self, forKey: .confidentiel) ?? false
        aValider = try c.decodeIfPresent(Bool.self, forKey: .aValider) ?? false
        annule = try c.decodeIfPresent(Bool.self, forKey: .annule) ?? false
    }

    public init(id: String, eleveId: String, eleveNom: String, classe: String? = nil, origine: String = "", urgent: Bool = false,
                envoyeLe: String? = nil, arriveeLe: String? = nil, reposJusqua: String? = nil, issue: String? = nil,
                confidentiel: Bool = false, aValider: Bool = false, annule: Bool = false) {
        self.id = id; self.eleveId = eleveId; self.eleveNom = eleveNom; self.classe = classe; self.origine = origine
        self.urgent = urgent; self.envoyeLe = envoyeLe; self.arriveeLe = arriveeLe; self.reposJusqua = reposJusqua
        self.issue = issue; self.confidentiel = confidentiel; self.aValider = aValider; self.annule = annule
    }
}

/// `GET /sante/mouvements/file`.
public struct FileInfirmerie: Decodable, Equatable, Sendable {
    public let infirmerie: EtatInfirmerie
    public let enRoute: [MouvementInfirmerie]
    public let presents: [MouvementInfirmerie]
    public let aValider: [MouvementInfirmerie]

    enum CodingKeys: String, CodingKey { case infirmerie, enRoute, presents, aValider }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        infirmerie = try c.decode(EtatInfirmerie.self, forKey: .infirmerie)
        enRoute = try c.decodeIfPresent([MouvementInfirmerie].self, forKey: .enRoute) ?? []
        presents = try c.decodeIfPresent([MouvementInfirmerie].self, forKey: .presents) ?? []
        aValider = try c.decodeIfPresent([MouvementInfirmerie].self, forKey: .aValider) ?? []
    }

    public init(infirmerie: EtatInfirmerie, enRoute: [MouvementInfirmerie] = [], presents: [MouvementInfirmerie] = [], aValider: [MouvementInfirmerie] = []) {
        self.infirmerie = infirmerie; self.enRoute = enRoute; self.presents = presents; self.aValider = aValider
    }
}

/// `POST /sante/mouvements/arrivees`. L'heure et le contexte sont ceux du serveur par défaut (« maintenant », « journee »).
public struct ArriveeBody: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let confidentiel: Bool
    public init(eleveId: String, confidentiel: Bool = false) { self.eleveId = eleveId; self.confidentiel = confidentiel }
}

/// `POST /sante/mouvements/{id}/issue`. Les issues « domicile », « transport » et « internat » passent par la remise (web).
public struct IssueBody: Encodable, Equatable, Sendable {
    public let issue: String
    public let secoursNumero: String?
    public init(issue: String, secoursNumero: String? = nil) { self.issue = issue; self.secoursNumero = secoursNumero }

    enum CodingKeys: String, CodingKey { case issue, secoursNumero }

    /// Une absence de numéro n'est pas envoyée (le serveur la lit comme « sans numéro »).
    public func encode(to e: Encoder) throws {
        var c = e.container(keyedBy: CodingKeys.self)
        try c.encode(issue, forKey: .issue)
        try c.encodeIfPresent(secoursNumero, forKey: .secoursNumero)
    }
}

/// Mouvement tel que le serveur le rend après une écriture (champs utiles seulement).
public struct MouvementRendu: Decodable, Equatable, Sendable {
    public let id: String
    public let eleveId: String
    public let issue: String?
}

public struct SignatureDuPai: Decodable, Equatable, Sendable {
    public let partie: String
    public let mode: String
    public let signeLe: String
    public let moi: Bool

    enum CodingKeys: String, CodingKey { case partie, mode, signeLe, moi }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        partie = try c.decode(String.self, forKey: .partie)
        mode = try c.decodeIfPresent(String.self, forKey: .mode) ?? ""
        signeLe = try c.decodeIfPresent(String.self, forKey: .signeLe) ?? ""
        moi = try c.decodeIfPresent(Bool.self, forKey: .moi) ?? false
    }

    public init(partie: String, mode: String = "", signeLe: String = "", moi: Bool = false) {
        self.partie = partie; self.mode = mode; self.signeLe = signeLe; self.moi = moi
    }
}

public struct VersionDuPai: Decodable, Equatable, Sendable {
    public let version: Int
    /// `a_signer`, `en_vigueur`, `remplacee`, `abandonnee`.
    public let statut: String
    public let ordonnanceRequise: Bool
    public let creeLe: String
    public let signatures: [SignatureDuPai]
    public let manquantes: [String]
    /// Ce que la signature engage (catalogue, jamais de contenu médical) ; l'empreinte est celle que le serveur compare.
    public let sorties: String
    public let empreinte: String
    public let consignes: [ConsigneDuPai]

    enum CodingKeys: String, CodingKey { case version, statut, ordonnanceRequise, creeLe, signatures, manquantes, sorties, empreinte, consignes }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        version = try c.decode(Int.self, forKey: .version)
        statut = try c.decode(String.self, forKey: .statut)
        ordonnanceRequise = try c.decodeIfPresent(Bool.self, forKey: .ordonnanceRequise) ?? false
        creeLe = try c.decodeIfPresent(String.self, forKey: .creeLe) ?? ""
        signatures = try c.decodeIfPresent([SignatureDuPai].self, forKey: .signatures) ?? []
        manquantes = try c.decodeIfPresent([String].self, forKey: .manquantes) ?? []
        sorties = try c.decodeIfPresent(String.self, forKey: .sorties) ?? ""
        empreinte = try c.decodeIfPresent(String.self, forKey: .empreinte) ?? ""
        consignes = try c.decodeIfPresent([ConsigneDuPai].self, forKey: .consignes) ?? []
    }

    public init(version: Int, statut: String, ordonnanceRequise: Bool = false, creeLe: String = "",
                signatures: [SignatureDuPai] = [], manquantes: [String] = [],
                sorties: String = "", empreinte: String = "", consignes: [ConsigneDuPai] = []) {
        self.version = version; self.statut = statut; self.ordonnanceRequise = ordonnanceRequise
        self.creeLe = creeLe; self.signatures = signatures; self.manquantes = manquantes
        self.sorties = sorties; self.empreinte = empreinte; self.consignes = consignes
    }
}

public struct ConsigneDuPai: Decodable, Equatable, Sendable {
    public let code: String
    public let libelle: String
    public init(code: String = "", libelle: String = "") { self.code = code; self.libelle = libelle }
}

/// `GET /sante/eleves/{id}/pai-v2` : `nil` quand l'élève n'a pas de PAI. Aucun contenu médical en N-1.
public struct PaiDeLEleve: Decodable, Equatable, Sendable {
    public let id: String
    public let eleveId: String
    public let etat: String
    public let versionEnVigueur: Int?
    public let du: String?
    public let au: String?
    public let echeance: String?
    /// `cercle`, `organisation`, `titulaire` ou `eleve`.
    public let lecture: String
    public let soinsSuspendus: Bool
    public let versions: [VersionDuPai]

    enum CodingKeys: String, CodingKey { case id, eleveId, etat, versionEnVigueur, du, au, echeance, lecture, soinsSuspendus, versions }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        eleveId = try c.decode(String.self, forKey: .eleveId)
        etat = try c.decode(String.self, forKey: .etat)
        versionEnVigueur = try c.decodeIfPresent(Int.self, forKey: .versionEnVigueur)
        du = try c.decodeIfPresent(String.self, forKey: .du)
        au = try c.decodeIfPresent(String.self, forKey: .au)
        echeance = try c.decodeIfPresent(String.self, forKey: .echeance)
        lecture = try c.decodeIfPresent(String.self, forKey: .lecture) ?? ""
        soinsSuspendus = try c.decodeIfPresent(Bool.self, forKey: .soinsSuspendus) ?? false
        versions = try c.decodeIfPresent([VersionDuPai].self, forKey: .versions) ?? []
    }

    public init(id: String, eleveId: String, etat: String, versionEnVigueur: Int? = nil, du: String? = nil, au: String? = nil,
                echeance: String? = nil, lecture: String = "", soinsSuspendus: Bool = false, versions: [VersionDuPai] = []) {
        self.id = id; self.eleveId = eleveId; self.etat = etat; self.versionEnVigueur = versionEnVigueur; self.du = du
        self.au = au; self.echeance = echeance; self.lecture = lecture; self.soinsSuspendus = soinsSuspendus; self.versions = versions
    }
}

/// `GET /sante/pai-v2/registre` (cercle de soins).
public struct LignePai: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let classe: String?
    public let etat: String
    public let versionASigner: Int?
    public let echeance: String?
    public let ordonnanceRequise: Bool
    public let aRegulariser: Bool
    public let soinsSuspendus: Bool

    enum CodingKeys: String, CodingKey {
        case id, eleveId, nom, prenom, classe, etat, versionASigner, echeance, ordonnanceRequise, aRegulariser, soinsSuspendus
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        eleveId = try c.decode(String.self, forKey: .eleveId)
        nom = try c.decode(String.self, forKey: .nom)
        prenom = try c.decode(String.self, forKey: .prenom)
        classe = try c.decodeIfPresent(String.self, forKey: .classe)
        etat = try c.decode(String.self, forKey: .etat)
        versionASigner = try c.decodeIfPresent(Int.self, forKey: .versionASigner)
        echeance = try c.decodeIfPresent(String.self, forKey: .echeance)
        ordonnanceRequise = try c.decodeIfPresent(Bool.self, forKey: .ordonnanceRequise) ?? false
        aRegulariser = try c.decodeIfPresent(Bool.self, forKey: .aRegulariser) ?? false
        soinsSuspendus = try c.decodeIfPresent(Bool.self, forKey: .soinsSuspendus) ?? false
    }

    public init(id: String, eleveId: String, nom: String, prenom: String, classe: String? = nil, etat: String,
                versionASigner: Int? = nil, echeance: String? = nil, ordonnanceRequise: Bool = false,
                aRegulariser: Bool = false, soinsSuspendus: Bool = false) {
        self.id = id; self.eleveId = eleveId; self.nom = nom; self.prenom = prenom; self.classe = classe; self.etat = etat
        self.versionASigner = versionASigner; self.echeance = echeance; self.ordonnanceRequise = ordonnanceRequise
        self.aRegulariser = aRegulariser; self.soinsSuspendus = soinsSuspendus
    }
}

public extension ApiClient {
    func etatInfirmerie() async throws -> EtatInfirmerie { try await get("/sante/infirmerie/etat") }

    func fileInfirmerie() async throws -> FileInfirmerie { try await get("/sante/mouvements/file") }

    func enregistrerArrivee(_ corps: ArriveeBody, cle: String? = nil) async throws -> MouvementRendu {
        try decoder(try await envoyer("POST", "/sante/mouvements/arrivees", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func poserIssue(_ mouvementId: String, _ corps: IssueBody, cle: String? = nil) async throws -> MouvementRendu {
        try decoder(try await envoyer("POST", "/sante/mouvements/\(seg(mouvementId))/issue", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func registrePai() async throws -> [LignePai] { try await get("/sante/pai-v2/registre") }

    /// `nil` : pas de PAI (le serveur répond `null`).
    func paiDeLEleve(_ eleveId: String) async throws -> PaiDeLEleve? { try await get("/sante/eleves/\(seg(eleveId))/pai-v2") }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur valide.
public extension Module {
    static let infirmerie = Module(id: "infirmerie", titre: "Infirmerie", ordre: 188, symbole: "cross.case")
    static let monPai = Module(id: "monPai", titre: "PAI", ordre: 189, symbole: "checkmark.shield")
}

public enum Sante {
    /// File de l'infirmerie et registre des PAI : qui saisit le registre (infirmière du cercle de soins) ; le serveur juge.
    public static let declarationInfirmerie = DeclarationModule(.infirmerie, priorite: 3) { c in c.profil == .personnel && c.a("sante.registre.saisir") }

    /// Le PAI de l'élève, ou de l'enfant pour une famille (lecture).
    public static let declarationPai = DeclarationModule(.monPai) { c in c.profil == .eleve || c.profil == .famille }

    /// Chemins de santé : aucune lecture ne doit passer par le cache hors ligne.
    public static let prefixeChemins = "/sante/"

    /// Issues que le mobile propose : la remise à la famille, à l'internat ou au transport passe par la fiche « famille et remise ».
    public static let issues = ["retour_classe", "secours", "parti_sans_autorisation", "non_arrive"]

    /// Numéros d'appel des secours que le serveur accepte.
    public static let numerosSecours = ["15", "18", "112", "114"]

    public static func libelleIssue(_ i: String) -> String {
        switch i {
        case "retour_classe": return "Retour en classe"
        case "secours": return "Pris en charge par les secours"
        case "parti_sans_autorisation": return "Parti sans autorisation"
        case "non_arrive": return "Jamais arrivé"
        case "domicile", "transport_famille", "internat": return "Remis"
        default: return i
        }
    }

    /// Issues dont une confirmation explicite est exigée : elles déclenchent une recherche ou les secours.
    public static func issueGrave(_ i: String) -> Bool { i == "secours" || i == "parti_sans_autorisation" || i == "non_arrive" }

    /// `secours` exige le numéro appelé ; les autres issues n'en portent pas. `nil` : recevable.
    public static func erreurIssue(_ issue: String, _ numero: String?) -> String? {
        if !issues.contains(issue) { return "Issue inconnue." }
        if issue == "secours" && !(numero.map(numerosSecours.contains) ?? false) { return "Indiquez le numéro appelé (15, 18, 112 ou 114)." }
        if issue != "secours" && numero != nil { return "Le numéro n'est demandé que pour les secours." }
        return nil
    }

    public static func corpsIssue(_ issue: String, _ numero: String?) -> IssueBody {
        IssueBody(issue: issue, secoursNumero: issue == "secours" ? numero : nil)
    }

    /// Intention d'écriture : une même issue pour un même mouvement (un rejeu de clé est refusé, 409).
    public static func intentionIssue(_ mouvementId: String, _ corps: IssueBody) -> String {
        "sante-issue:\(mouvementId)\u{1F}\(corps.issue)\u{1F}\(corps.secoursNumero ?? "")"
    }

    public static func intentionArrivee(_ corps: ArriveeBody) -> String { "sante-arrivee:\(corps.eleveId)\u{1F}\(corps.confidentiel)" }

    /// Libellé d'une cause de fermeture ou de l'absence de soignant.
    public static func libelleCause(_ cause: String?) -> String {
        switch cause {
        case "fermeture": return "Infirmerie fermée"
        case "sans_soignant": return "Aucun soignant en fonction"
        case nil: return ""
        default: return "Infirmerie indisponible"
        }
    }

    public static func libelleEtatPai(_ etat: String) -> String {
        switch etat {
        case "en_vigueur": return "En vigueur"
        case "a_signer": return "À signer"
        case "brouillon": return "En préparation"
        case "retire": return "Retiré"
        case "expire": return "Expiré"
        default: return etat
        }
    }

    public static func libelleStatutVersion(_ statut: String) -> String {
        switch statut {
        case "a_signer": return "À signer"
        case "en_vigueur": return "En vigueur"
        case "remplacee": return "Remplacée"
        case "abandonnee": return "Abandonnée"
        default: return statut
        }
    }

    public static func libellePartie(_ p: String) -> String {
        switch p {
        case "medecin": return "Médecin"
        case "titulaire": return "Responsable légal"
        case "chef": return "Chef d'établissement"
        case "infirmier": return "Infirmière"
        case "eleve": return "Élève"
        default: return p
        }
    }

    /// Signatures encore attendues, en libellés ; vide quand rien ne manque.
    public static func manquantes(_ v: VersionDuPai) -> [String] { v.manquantes.map(libellePartie) }

    /// Version à lire d'abord : celle à signer, sinon celle en vigueur, sinon la plus récente.
    public static func versionAffichee(_ p: PaiDeLEleve) -> VersionDuPai? {
        p.versions.first { $0.statut == "a_signer" } ?? p.versions.first { $0.statut == "en_vigueur" } ?? p.versions.max { $0.version < $1.version }
    }

    /// Lignes du registre qui demandent une action, d'abord.
    public static func aTraiter(_ l: LignePai) -> Bool { l.versionASigner != nil || l.aRegulariser || l.soinsSuspendus }
}

/// Ce que l'établissement dit de son infirmerie (SAN-105), miroir de `Sante.kt`. L'astreinte n'est rendue qu'au personnel.
public struct DeclarationInfirmerie: Decodable, Equatable, Sendable {
    public let lieu: String?
    public let horaires: String?
    public let telephone: String?
    public let astreinte: String?

    /// Les lignes à afficher ; vide tant que l'établissement n'a rien saisi.
    public var lignes: [String] {
        [lieu.map { "Où : \($0)" }, horaires.map { "Horaires : \($0)" }, telephone.map { "Téléphone : \($0)" },
         astreinte.map { "En dehors des horaires : \($0)" }].compactMap { $0 }
    }
}

public extension ApiClient {
    func declarationInfirmerie() async throws -> DeclarationInfirmerie { try await get("/sante/infirmerie/declaration") }
}
