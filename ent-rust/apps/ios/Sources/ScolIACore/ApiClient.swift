import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

public struct RequeteHttp: Sendable, Equatable, CustomStringConvertible {
    /// Jamais d'en-tête Authorization ni de corps dans un journal.
    public var description: String { "RequeteHttp(\(methode) \(url.absoluteString))" }
    public let methode: String
    public let url: URL
    public let entetes: [String: String]
    public let corps: Data?
}

public struct ReponseHttp: Sendable {
    public let statut: Int
    public let corps: Data
    public init(statut: Int, corps: Data) { self.statut = statut; self.corps = corps }
}

/// Transport HTTP abstrait (URLSession en vrai, faux serveur dans les tests).
public protocol Transport: Sendable {
    func executer(_ requete: RequeteHttp) async throws -> ReponseHttp
}

/// Enveloppe d'erreur codée du serveur (contrat mobile §5.3, MB1) :
/// `{ "erreur": { code, message, champs, reessayer_apres_s, trace } }`. Le `code` (`domaine.cause`)
/// est la seule chose que l'appli interprète.
public struct ErreurCodee: Codable, Equatable, Sendable {
    public struct Champ: Codable, Equatable, Sendable {
        public let champ: String
        public let code: String
        public init(champ: String, code: String) { self.champ = champ; self.code = code }
    }
    public let code: String
    public let message: String
    public let champs: [Champ]
    public let reessayerApresS: Int?
    public let trace: String?

    enum CodingKeys: String, CodingKey {
        case code, message, champs, trace
        case reessayerApresS = "reessayer_apres_s"
    }

    public init(code: String, message: String = "", champs: [Champ] = [], reessayerApresS: Int? = nil, trace: String? = nil) {
        self.code = code; self.message = message; self.champs = champs; self.reessayerApresS = reessayerApresS; self.trace = trace
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        code = try c.decode(String.self, forKey: .code)
        message = try c.decodeIfPresent(String.self, forKey: .message) ?? ""
        champs = try c.decodeIfPresent([Champ].self, forKey: .champs) ?? []
        reessayerApresS = try c.decodeIfPresent(Int.self, forKey: .reessayerApresS)
        trace = try c.decodeIfPresent(String.self, forKey: .trace)
    }
}

struct EnveloppeErreur: Decodable { let erreur: ErreurCodee }

/// Erreurs traduites pour l'interface. Jamais de jeton dans les messages.
public enum ErreurApi: Error, Equatable, LocalizedError {
    /// 401 : session expirée ou révoquée à distance.
    case nonAuthentifie
    /// 403 : refusé par le serveur (les droits sont vérifiés côté serveur, D-003).
    case interdit(String)
    case introuvable(String)
    case refus(Int, String)
    case serveur(Int)
    case horsLigne
    case format
    /// 400 / 401 `auth.refusee` / 409 / 422 / 423… portant l'enveloppe codée (code, champs, délai, trace).
    case codee(Int, ErreurCodee)
    /// 426 `appli.trop_ancienne` : écran de mise à jour.
    case appliTropAncienne(String)
    /// 429 `debit.depasse` : attendre `reessayerApresS`, ne jamais rejouer en boucle.
    case debitDepasse(String, Int?)

    /// Code stable du serveur, quand la réponse portait l'enveloppe.
    public var code: String? {
        switch self {
        case .codee(_, let e): return e.code
        case .appliTropAncienne: return "appli.trop_ancienne"
        case .debitDepasse: return "debit.depasse"
        default: return nil
        }
    }

    public var errorDescription: String? {
        switch self {
        case .nonAuthentifie: return "Session expirée : reconnectez-vous."
        case .interdit(let m), .introuvable(let m), .refus(_, let m), .appliTropAncienne(let m), .debitDepasse(let m, _): return m
        case .codee(_, let e): return e.message.isEmpty ? "Demande refusée." : e.message
        case .serveur(let s): return "Erreur du serveur (\(s)). Réessayez plus tard."
        case .horsLigne: return "Pas de connexion au serveur."
        case .format: return "Réponse inattendue du serveur."
        }
    }
}

/// Client typé de l'API. `baseURL` = adresse de l'établissement (D-012).
public final class ApiClient: @unchecked Sendable {
    public let baseURL: URL
    private let transport: Transport
    private let jeton: @Sendable () -> String?
    private let etablissementIdLabo: String?
    /// Valeur de `X-ScolIA-Appli` (§5.2) : `ios/<version> (build <n>)`. Le serveur répond alors par
    /// l'enveloppe d'erreur codée et exige `Idempotency-Key` sur les écritures.
    public let appli: String
    private let nouvelleCle: @Sendable () -> String
    /// MB4c : clé d'appareil ; signe les gestes ★ (présence du titulaire) et l'enrôlement. Absent : aucune signature.
    private let signataire: SignataireAppareil?
    /// Horloge en secondes Unix (injectable pour les tests).
    private let maintenantS: @Sendable () -> Int64

    public static let enTeteAppli = "X-ScolIA-Appli"
    public static let appliInconnue = "ios/0.0.0 (build 0)"

    /// Plateforme et version, aucun identifiant d'appareil.
    public static func valeurAppli(plateforme: String, version: String, build: String) -> String {
        "\(plateforme)/\(version) (build \(build))"
    }

    static let decodeur: JSONDecoder = {
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        return d
    }()
    /// Sans stratégie : types aux clés explicites et JSON WebAuthn (camelCase).
    static let decodeurBrut = JSONDecoder()
    static let encodeur: JSONEncoder = {
        let e = JSONEncoder()
        e.keyEncodingStrategy = .convertToSnakeCase
        e.outputFormatting = [.sortedKeys]
        return e
    }()

    public init(baseURL: URL, transport: Transport, jeton: @escaping @Sendable () -> String?, etablissementIdLabo: String? = nil,
                appli: String = ApiClient.appliInconnue,
                nouvelleCle: @escaping @Sendable () -> String = { UUID().uuidString.lowercased() },
                signataire: SignataireAppareil? = nil,
                maintenantS: @escaping @Sendable () -> Int64 = { Int64(Date().timeIntervalSince1970) }) {
        self.baseURL = baseURL
        self.transport = transport
        self.jeton = jeton
        self.etablissementIdLabo = etablissementIdLabo
        self.appli = appli
        self.nouvelleCle = nouvelleCle
        self.signataire = signataire
        self.maintenantS = maintenantS
    }

    /// MB4c : lie cet appareil à la session courante (`POST /mobile/appareils`, signé par la clé qu'il présente).
    /// La clé de l'appareil est créée une fois et réutilisée ; le serveur la rattache à la nouvelle session.
    func enrolerAppareil(nom: String, plateforme: String) async throws {
        guard let s = signataire else { return }
        let cle = try s.clePublique() ?? s.creerCle()
        var champs: [String: Any] = [
            "nom": String(nom.trimmingCharacters(in: .whitespaces).prefix(80)), "plateforme": plateforme, "cle_publique": cle,
            "verrou_configure": s.verrouConfigure(),
        ]
        if let courante = s.cleCourante() { champs["cle_courante"] = courante }
        let corps = try JSONSerialization.data(withJSONObject: champs, options: [.sortedKeys])
        _ = try await envoyer("POST", SignatureAppareil.cheminEnrolement, corps: corps)
    }

    /// MB4 : signature d'appareil. Geste ★ (ou enrôlement) : clé de présence ; toute autre requête : clé courante, sans
    /// rien demander. Sans clé ou si le titulaire refuse, la requête part sans signature : le serveur juge, jamais de repli
    /// d'une clé sur l'autre.
    private func signer(_ methode: String, _ chemin: String, _ corps: Data, _ entetes: inout [String: String]) async {
        guard let s = signataire else { return }
        let sensible = SignatureAppareil.estGesteSensible(methode: methode, chemin: chemin)
        let enrolement = methode == "POST" && chemin == SignatureAppareil.cheminEnrolement
        let t = maintenantS()
        let message = SignatureAppareil.message(methode: methode, cheminEtRequete: chemin, corps: corps,
                                                cleIdempotence: entetes["Idempotency-Key"], instant: t, presence: sensible)
        let sig: Data?
        if sensible || enrolement { sig = await s.signer(message, presence: sensible) } else { sig = s.signerCourant(message) }
        if let sig { entetes[SignatureAppareil.enTete] = SignatureAppareil.valeurEnTete(instant: t, presence: sensible, signature: sig) }
    }

    // MARK: Authentification

    public func etablissementDeLAdresse() async throws -> EtablissementPublic {
        try await get("/auth/etablissement", authentifie: false)
    }

    public func login(email: String, motDePasse: String) async throws -> LoginResponse {
        var corps: [String: Any] = ["email": email.trimmingCharacters(in: .whitespaces), "password": motDePasse, "client": clientMobile]
        if let e = etablissementIdLabo { corps["etablissement_id"] = e }
        let data = try await envoyer("POST", "/auth/login", corps: try JSONSerialization.data(withJSONObject: corps), authentifie: false)
        return try decoder(data, brut: true)
    }

    public func passkeyLoginStart(email: String) async throws -> PasskeyChallenge {
        var corps: [String: Any] = ["email": email.trimmingCharacters(in: .whitespaces), "client": clientMobile]
        if let e = etablissementIdLabo { corps["etablissement_id"] = e }
        let data = try await envoyer("POST", "/auth/passkey/login/start", corps: try JSONSerialization.data(withJSONObject: corps), authentifie: false)
        return try decoder(data, brut: true)
    }

    /// `credential` : objet JSON WebAuthn (camelCase), construit par `PasskeyPont`.
    public func passkeyLoginFinish(token: String, credential: [String: Any]) async throws -> AuthSession {
        let corps = try JSONSerialization.data(withJSONObject: ["token": token, "credential": credential])
        return try decoder(try await envoyer("POST", "/auth/passkey/login/finish", corps: corps, authentifie: false), brut: true)
    }

    /// Aperçu d'une invitation d'agent (lien `/invitation-personnel?token=…`). Public : le jeton est la preuve ; toute
    /// invitation non valide reçoit la même réponse 400, affichée telle quelle sans en déduire la cause.
    public func consulterInvitationAgent(jeton: String) async throws -> InvitationAgentApercu {
        let corps = try JSONSerialization.data(withJSONObject: ["token": jeton])
        return try decoder(try await envoyer("POST", "/invitations/personnel/consulter", corps: corps, authentifie: false), brut: true)
    }

    /// Accepte l'invitation. Nouvelle identité : sans session. Identité existante : `authentifie: true` (session de ce
    /// compte) et `confirmerRattachement`.
    public func accepterInvitationAgent(jeton: String, _ a: InvitationAgentAcceptation, authentifie: Bool = false) async throws -> InvitationAgentAcceptee {
        var corps: [String: Any] = ["token": jeton, "confirmer_rattachement": a.confirmerRattachement]
        if let v = a.motDePasse { corps["mot_de_passe"] = v }
        if let v = a.email { corps["email"] = v }
        if let v = a.nomAffiche { corps["nom_affiche"] = v }
        let data = try await envoyer("POST", "/invitations/personnel/accepter", corps: try JSONSerialization.data(withJSONObject: corps), authentifie: authentifie)
        return try decoder(data, brut: true)
    }

    public func passkeyRegisterStart() async throws -> PasskeyChallenge {
        try decoder(try await envoyer("POST", "/auth/passkey/register/start", corps: Data("{}".utf8)), brut: true)
    }

    public func passkeyRegisterFinish(token: String, credential: [String: Any], nom: String, motDePasse: String) async throws {
        let corps = try JSONSerialization.data(withJSONObject: [
            "token": token, "credential": credential, "name": nom, "current_password": motDePasse,
        ])
        _ = try await envoyer("POST", "/auth/passkey/register/finish", corps: corps)
    }

    public func me() async throws -> Me { try await get("/auth/me") }
    public func mesDroits() async throws -> [Droit] { try await get("/roles/mes-droits") }
    public func sessions() async throws -> [SessionAppareil] { try await get("/auth/sessions") }
    public func revoquerSession(_ id: String) async throws { _ = try await envoyer("DELETE", "/auth/sessions/\(seg(id))", corps: nil) }
    public func logout() async throws { _ = try await envoyer("POST", "/auth/logout", corps: nil) }

    /// MB0 (DS3) : la réponse ne renvoie jamais le jeton, seulement l'identifiant de l'inscription.
    public func enregistrerPush(plateforme: String, jeton: String, appId: String, cle: String? = nil) async throws -> PushDevice {
        try decoder(try await envoyer("POST", "/devices/push", corps: try Self.encodeur.encode(["platform": plateforme, "token": jeton, "app_id": appId]), cle: cle))
    }

    /// DS4 : désinscription à la déconnexion.
    public func desinscrirePush(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("DELETE", "/devices/push/\(seg(id))", corps: nil, cle: cle)
    }

    // MARK: EDT et appel

    public func mesCreneaux(jour: String) async throws -> [EdtCreneau] { try await get(Chemins.mesCreneaux(jour)) }
    public func edtEleve(_ id: String, jour: String) async throws -> [EdtCreneau] { try await get(Chemins.edtEleve(id, jour)) }

    public func ouvrirAppel(creneauId: String, jour: String, cle: String? = nil) async throws -> Appel {
        try await post("/appels", ["creneau_id": creneauId, "jour": jour], cle: cle)
    }

    public func appel(_ id: String) async throws -> Appel { try await get("/appels/\(seg(id))") }

    /// Réponse 204 sans corps.
    public func marquer(appelId: String, eleveId: String, etat: EtatAppel, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/appels/\(seg(appelId))/lignes", corps: try Self.encodeur.encode(["eleve_id": eleveId, "etat": etat.rawValue]), cle: cle)
    }

    public func clore(appelId: String, cle: String? = nil) async throws -> Appel {
        try decoder(try await envoyer("POST", "/appels/\(seg(appelId))/clore", corps: Data("{}".utf8), cle: cle))
    }

    // MARK: Famille, absences, vie scolaire

    public func mesEnfants() async throws -> [EnfantFamille] { try await get(Chemins.enfants) }
    public func resumeEnfant(_ id: String) async throws -> FamilleResume { try await get("/famille/enfants/\(seg(id))/resume") }
    public func justifierAbsence(_ id: String, motif: String, cle: String? = nil) async throws -> Absence {
        try await post("/absences/\(seg(id))/justifier", ["motif_justif": motif.trimmingCharacters(in: .whitespacesAndNewlines)], cle: cle)
    }
    public func absencesATraiter(jour: String? = nil) async throws -> [Absence] {
        try await get("/vs/absences" + (jour.map { "?jour=\(q($0))" } ?? ""))
    }

    // MARK: Notes

    public func periodesNotes() async throws -> [NotePeriode] { try await get("/note-periodes") }
    public func notes(_ eleveId: String) async throws -> [Note] { try await get(Chemins.notes(eleveId)) }
    public func devoirsClasse(periodeId: String, classe: String) async throws -> [Devoir] {
        try await get("/devoirs?periode_id=\(q(periodeId))&classe=\(q(classe))")
    }
    public func moyennes(_ eleveId: String, periodeId: String) async throws -> [MoyenneMatiere] {
        try await get("/eleves/\(seg(eleveId))/moyennes?periode_id=\(q(periodeId))")
    }
    public func devoirsEleve(_ eleveId: String, periodeId: String) async throws -> [Devoir] {
        try await get("/eleves/\(seg(eleveId))/devoirs?periode_id=\(q(periodeId))")
    }
    public func effectif(classe: String, jour: String) async throws -> Effectif {
        try await get("/classes/\(seg(classe))/effectif?jour=\(q(jour))")
    }

    // MARK: Cahier de textes, messagerie, annonces

    public func cahierEleve(eleveId: String?, jour: String) async throws -> [SeanceCahier] { try await get(Chemins.cahierEleve(eleveId, jour: jour)) }
    /// Personnel : cahier de textes d'une classe de son périmètre.
    public func cahierSeances(jour: String) async throws -> [SeanceCahier] { try await get(Chemins.cahierSeances(jour: jour)) }
    public func fils() async throws -> [MsgFil] { try await get(Chemins.fils) }
    public func fil(_ id: String) async throws -> FilDetail { try await get("/messages/fils/\(seg(id))") }
    public func repondre(filId: String, corps: String, cle: String? = nil) async throws -> Message {
        try await post("/messages/fils/\(seg(filId))/repondre", ["corps": corps], cle: cle)
    }
    /// Annonces de l'établissement : personnel seulement (403 pour une famille ou un élève).
    public func annonces() async throws -> [Annonce] { try await get("/annonces") }
    /// Annonces visibles par la famille d'un élève (ciblage par classe), pour l'élève ou son parent (MB2).
    public func annoncesEleve(_ eleveId: String) async throws -> [Annonce] { try await get("/eleves/\(seg(eleveId))/annonces") }
    public func notifications() async throws -> [NotificationEnt] { try await get("/notifications") }

    // MARK: Saisie des notes : grille d'évaluation `/eva/*`

    /// Cours où le compte saisit (`droit = saisie`) ou lit la grille.
    public func evaEnseignements() async throws -> [EnseignementEva] { try await get("/eva/enseignements") }
    public func evaPeriodes(coursId: String) async throws -> [PeriodeEva] { try await get("/eva/cours/\(seg(coursId))/periodes") }
    public func evaGrille(coursId: String, periodeId: String) async throws -> GrilleEva {
        try await get("/eva/grille?cours_id=\(q(coursId))&periode_id=\(q(periodeId))")
    }

    /// 201 : la colonne créée (ouverte, non publiée).
    public func creerEvaluation(_ body: CreerEvaluationEvaBody, cle: String? = nil) async throws -> EvaluationEva {
        try decoder(try await envoyer("POST", "/eva/evaluations", corps: try Self.encodeur.encode(body), cle: cle))
    }

    /// Saisie par lot : une issue par case (`ecrit`, `inchange`, `vide`, `conflit`, `refuse`), jamais d'écrasement.
    public func saisirNotes(_ body: SaisieEvaBody, cle: String? = nil) async throws -> SaisieEvaRetour {
        try decoder(try await envoyer("POST", "/eva/saisie", corps: try Self.encodeur.encode(body), cle: cle))
    }

    /// `maintenant` (les familles voient les notes) ou `retirer` (motif écrit de 3 à 500 caractères).
    public func publierEvaluation(_ evaluationId: String, action: String, motif: String? = nil, cle: String? = nil) async throws -> EvaluationEva {
        let corps = PublierEvaBody(action: action, motif: motif.map { $0.trimmingCharacters(in: .whitespacesAndNewlines) })
        return try decoder(try await envoyer("POST", "/eva/evaluations/\(seg(evaluationId))/publication", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    // MARK: Signaler un incident (registre des violations, socle 27)

    /// 201 : la référence (`V-2027-003`), l'avancement et un merci ; la direction est alertée par le serveur.
    public func declarerIncident(_ body: DeclarationIncidentBody, cle: String? = nil) async throws -> MaDeclaration {
        try decoder(try await envoyer("POST", "/rgpd/violations/declarations", corps: try Self.encodeur.encode(body), cle: cle))
    }

    /// Mes déclarations : référence et avancement seulement (R-RG32).
    public func mesDeclarations() async throws -> [MaDeclaration] { try await get("/rgpd/violations/declarations") }

    // MARK: Mécanique

    public func getBrut(_ chemin: String) async throws -> Data { try await envoyer("GET", chemin, corps: nil) }

    public func get<T: Decodable>(_ chemin: String, authentifie: Bool = true) async throws -> T {
        try decoder(try await envoyer("GET", chemin, corps: nil, authentifie: authentifie))
    }

    /// `cle` : clé d'idempotence de l'intention d'écriture ; un nouvel essai de la même intention repasse la
    /// même clé (le serveur rejoue la première réponse). Sans clé, une clé neuve est tirée pour cet envoi.
    func post<T: Decodable>(_ chemin: String, _ corps: [String: String], cle: String? = nil) async throws -> T {
        try decoder(try await envoyer("POST", chemin, corps: try Self.encodeur.encode(corps), cle: cle))
    }

    public func decoder<T: Decodable>(_ data: Data, brut: Bool = false) throws -> T {
        do {
            return try (brut ? Self.decodeurBrut : Self.decodeur).decode(T.self, from: data)
        } catch {
            throw ErreurApi.format
        }
    }

    func envoyer(_ methode: String, _ chemin: String, corps: Data?, authentifie: Bool = true, cle: String? = nil, supplement: [String: String] = [:]) async throws -> Data {
        guard let url = URL(string: baseURL.absoluteString.trimmingSuffix("/") + chemin) else { throw ErreurApi.format }
        var entetes = ["Accept": "application/json", Self.enTeteAppli: appli]
        entetes.merge(supplement) { _, nouveau in nouveau }
        if corps != nil { entetes["Content-Type"] = "application/json" }
        if authentifie {
            guard let t = jeton() else { throw ErreurApi.nonAuthentifie }
            entetes["Authorization"] = "Bearer \(t)"
            // Toute écriture authentifiée porte une clé d'idempotence (§5.2) ; `/auth/*` est hors registre.
            if ["POST", "PUT", "PATCH", "DELETE"].contains(methode) && !chemin.hasPrefix("/auth") {
                entetes["Idempotency-Key"] = cle ?? nouvelleCle()
            }
        }
        if authentifie { await signer(methode, chemin, corps ?? Data(), &entetes) }
        let reponse: ReponseHttp
        do {
            reponse = try await transport.executer(RequeteHttp(methode: methode, url: url, entetes: entetes, corps: corps))
        } catch let e as ErreurApi {
            throw e
        } catch is CancellationError {
            throw CancellationError()
        } catch {
            if Task.isCancelled { throw CancellationError() }
            throw ErreurApi.horsLigne
        }
        if (200..<300).contains(reponse.statut) { return reponse.corps }
        throw Self.erreur(reponse, authentifie: authentifie, chemin: chemin)
    }

    /// Lit un fichier à une adresse signée remise par le serveur. Adresse relative : l'API, avec la session ; adresse
    /// absolue : le magasin de fichiers, **sans** jeton (la signature de l'adresse est la seule preuve).
    func octetsSignes(_ adresse: String) async throws -> Data {
        if adresse.hasPrefix("/") { return try await envoyer("GET", adresse, corps: nil) }
        guard let url = URL(string: adresse) else { throw ErreurApi.format }
        return try await executerHorsApi(RequeteHttp(methode: "GET", url: url, entetes: [:], corps: nil))
    }

    /// Envoie des octets à une adresse signée (`PUT`) avec les en-têtes signés ; même règle d'adresse que `octetsSignes`.
    func envoyerOctetsSignes(_ adresse: String, entetesSignes: [(String, String)], _ octets: Data) async throws {
        var entetes: [String: String] = [:]
        for (nom, valeur) in entetesSignes where nom.lowercased() != "content-length" { entetes[nom] = valeur }
        var complete = adresse
        if adresse.hasPrefix("/") {
            guard let t = jeton() else { throw ErreurApi.nonAuthentifie }
            entetes["Authorization"] = "Bearer \(t)"
            entetes["Idempotency-Key"] = nouvelleCle()
            complete = baseURL.absoluteString.trimmingSuffix("/") + adresse
            await signer("PUT", adresse, octets, &entetes)
        }
        guard let url = URL(string: complete) else { throw ErreurApi.format }
        _ = try await executerHorsApi(RequeteHttp(methode: "PUT", url: url, entetes: entetes, corps: octets))
    }

    private func executerHorsApi(_ requete: RequeteHttp) async throws -> Data {
        let reponse: ReponseHttp
        do {
            reponse = try await transport.executer(requete)
        } catch is CancellationError {
            throw CancellationError()
        } catch {
            throw ErreurApi.horsLigne
        }
        guard (200..<300).contains(reponse.statut) else { throw ErreurApi.format }
        return reponse.corps
    }

    /// Routes authentifiées où un 401 signifie « mot de passe actuel refusé », jamais « session perdue ».
    public static let refus401Attendu: Set<String> = ["/auth/passkey/register/finish", "/auth/password"]

    /// Traduit une réponse d'erreur : enveloppe codée d'abord, texte court du serveur en repli (anciennes routes).
    static func erreur(_ reponse: ReponseHttp, authentifie: Bool, chemin: String = "") -> ErreurApi {
        let e = try? decodeurBrut.decode(EnveloppeErreur.self, from: reponse.corps).erreur
        let texte = String(decoding: reponse.corps, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
        func message(_ defaut: String) -> String {
            if let m = e?.message, !m.isEmpty, m.count <= 500 { return m }
            // Jamais de JSON ni de HTML brut à l'écran.
            return (texte.isEmpty || texte.count > 300 || texte.hasPrefix("<") || texte.hasPrefix("{")) ? defaut : texte
        }
        switch reponse.statut {
        // 401 = identifiants refusés (pas de purge) seulement sur une route sans jeton (connexion) ou qui redemande le
        // mot de passe (`refus401Attendu`) quand le serveur dit `auth.refusee` (MB2 : il pose `session.expiree` sur un
        // jeton mort, même là). Ailleurs, c'est toujours une session perdue.
        case 401:
            let p = chemin.split(separator: "?", maxSplits: 1).first.map(String.init) ?? chemin
            let refusAttendu = refus401Attendu.contains(p) && (e == nil || e?.code == "auth.refusee")
            guard !authentifie || refusAttendu else { return .nonAuthentifie }
            if let e { return .codee(401, e) }
            return .refus(401, message("Identifiants incorrects."))
        case 403: return .interdit(message("Action non autorisée."))
        case 404: return .introuvable(message("Élément introuvable."))
        case 426: return .appliTropAncienne(message("Mettez l'application à jour pour continuer."))
        case 429: return .debitDepasse(message("Trop de demandes : réessayez dans un instant."), e?.reessayerApresS)
        case 400..<500:
            if let e { return .codee(reponse.statut, ErreurCodee(code: e.code, message: message("Demande refusée."), champs: e.champs, reessayerApresS: e.reessayerApresS, trace: e.trace)) }
            return .refus(reponse.statut, message("Demande refusée."))
        default: return .serveur(reponse.statut)
        }
    }
}

/// Chemins de lecture partagés (cache hors ligne).
public enum Chemins {
    public static func mesCreneaux(_ jour: String) -> String { "/edt/mes-creneaux?jour=\(q(jour))" }
    public static func edtEleve(_ id: String, _ jour: String) -> String { "/eleves/\(seg(id))/edt?jour=\(q(jour))" }
    /// Séances du cahier de textes, de quatorze jours avant à quatorze jours après `jour`.
    public static func cahierEleve(_ eleveId: String?, jour: String) -> String { "/cahier/mon-cahier?\(plageCahier(jour))" + (eleveId.map { "&eleve_id=\(q($0))" } ?? "") }
    public static func cahierSeances(jour: String) -> String { "/cahier/seances?\(plageCahier(jour))" }
    private static func plageCahier(_ jour: String) -> String {
        let f = DateFormatter()
        f.calendar = Calendar(identifier: .gregorian)
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "UTC")
        f.dateFormat = "yyyy-MM-dd"
        guard let d = f.date(from: jour) else { return "du=\(q(jour))&au=\(q(jour))" }
        return "du=\(f.string(from: d.addingTimeInterval(-14 * 86_400)))&au=\(f.string(from: d.addingTimeInterval(14 * 86_400)))"
    }
    public static func notes(_ eleveId: String) -> String { "/eleves/\(seg(eleveId))/notes" }
    public static let fils = "/messages/fils"
    public static let enfants = "/famille/enfants"
}

private let nonReserves: CharacterSet = {
    var c = CharacterSet.alphanumerics.intersection(CharacterSet(charactersIn: Unicode.Scalar(0)...Unicode.Scalar(127)))
    c.insert(charactersIn: "-._~")
    return c
}()

/// Encode un segment de chemin ou une valeur de paramètre (« 3e A » → `3e%20A`).
func seg(_ s: String) -> String { s.addingPercentEncoding(withAllowedCharacters: nonReserves) ?? s }
func q(_ s: String) -> String { seg(s) }

extension String {
    func trimmingSuffix(_ suffixe: String) -> String {
        var s = self
        while s.hasSuffix(suffixe) { s.removeLast(suffixe.count) }
        return s
    }
}

/// Transport réel. Pas de redirection suivie, pas de cache HTTP disque, pas de cookies.
public final class TransportURLSession: NSObject, Transport, URLSessionTaskDelegate, @unchecked Sendable {
    private lazy var session: URLSession = {
        let conf = URLSessionConfiguration.ephemeral
        conf.timeoutIntervalForRequest = 15 // §5.8 : l'appli abandonne à 15 s
        conf.httpShouldSetCookies = false
        conf.urlCache = nil
        return URLSession(configuration: conf, delegate: self, delegateQueue: nil)
    }()
    private let userAgent: String
    private let autoriserHttp: Bool

    /// `autoriserHttp` : labo local en Debug seulement ; sinon HTTPS obligatoire (en plus d'ATS).
    public init(userAgent: String = "ScolIA-iOS", autoriserHttp: Bool = false) {
        self.userAgent = userAgent; self.autoriserHttp = autoriserHttp
    }

    public func executer(_ r: RequeteHttp) async throws -> ReponseHttp {
        try Self.verifierSchema(r.url, autoriserHttp: autoriserHttp)
        var req = URLRequest(url: r.url)
        req.httpMethod = r.methode
        req.httpBody = r.corps
        for (k, v) in r.entetes { req.setValue(v, forHTTPHeaderField: k) }
        req.setValue(userAgent, forHTTPHeaderField: "User-Agent")
        let (data, rep) = try await session.data(for: req)
        return ReponseHttp(statut: (rep as? HTTPURLResponse)?.statusCode ?? 0, corps: data)
    }

    static func verifierSchema(_ url: URL, autoriserHttp: Bool) throws {
        let schema = url.scheme?.lowercased()
        guard schema == "https" || (autoriserHttp && schema == "http") else { throw URLError(.secureConnectionFailed) }
    }

    public func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                           newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(nil) // Jamais de redirection : le jeton ne doit pas partir ailleurs.
    }
}
