import Foundation

/// Stockage sécurisé du jeton (iOS : Keychain, `WhenUnlockedThisDeviceOnly`).
public protocol CoffreJeton: AnyObject, Sendable {
    func lire() -> String?
    func ecrire(_ jeton: String)
    func effacer()
}

public final class CoffreMemoire: CoffreJeton, @unchecked Sendable {
    private var j: String?
    private let verrou = NSLock()
    public init(_ j: String? = nil) { self.j = j }
    public func lire() -> String? { verrou.lock(); defer { verrou.unlock() }; return j }
    public func ecrire(_ jeton: String) { verrou.lock(); j = jeton; verrou.unlock() }
    public func effacer() { verrou.lock(); j = nil; verrou.unlock() }
}

/// Authentificateur natif (AuthenticationServices sur iOS).
public protocol AuthentificateurPasskey: Sendable {
    func signer(_ demande: PasskeyPont.DemandeAssertion) async throws -> PasskeyPont.Assertion
    func creer(_ demande: PasskeyPont.DemandeCreation) async throws -> (credentialId: Data, attestationObject: Data, clientDataJSON: Data)
}

/// Identifiant de l'inscription de notification (pas le jeton, jamais renvoyé, DS3), gardé pour la
/// désinscription à la déconnexion (DS4).
public protocol MemoirePush: AnyObject, Sendable {
    func lire() -> String?
    func ecrire(_ id: String)
    func effacer()
}

public final class MemoirePushMemoire: MemoirePush, @unchecked Sendable {
    private var id: String?
    private let verrou = NSLock()
    public init() {}
    public func lire() -> String? { verrou.lock(); defer { verrou.unlock() }; return id }
    public func ecrire(_ id: String) { verrou.lock(); self.id = id; verrou.unlock() }
    public func effacer() { verrou.lock(); id = nil; verrou.unlock() }
}

/// Push : interface prête, fournisseur non choisi (APNs direct, relais…). Par défaut : rien.
public protocol FournisseurPush: Sendable {
    var plateforme: String { get }
    func jetonAppareil() async -> String?
}

public struct PushInactif: FournisseurPush {
    public init() {}
    public let plateforme = "ios"
    public func jetonAppareil() async -> String? { nil }
}

public enum EtatConnexion: Equatable, Sendable {
    case deconnecte
    /// Mot de passe accepté, passkey exigée en second facteur.
    case secondFacteur(PasskeyChallenge)
    case connecte(Me, Espace)
}

/// Parcours de connexion : passkey d'abord (D-009), mot de passe en secours,
/// session `client: "mobile"` (D-011), jeton au coffre.
public final class ServiceConnexion: @unchecked Sendable {
    let client: ApiClient
    let coffre: CoffreJeton
    let cache: Cache
    let passkey: AuthentificateurPasskey
    let push: FournisseurPush
    let memoirePush: MemoirePush
    let rpId: String
    let appId: String
    /// MB4c : nom affiché dans « Mes appareils ».
    let nomAppareil: String

    public init(client: ApiClient, coffre: CoffreJeton, cache: Cache, passkey: AuthentificateurPasskey,
                push: FournisseurPush = PushInactif(), memoirePush: MemoirePush = MemoirePushMemoire(),
                rpId: String = LecteurRattachement.domaineScolia, appId: String = "fr.scolia.mobile",
                nomAppareil: String = "iPhone") {
        self.client = client; self.coffre = coffre; self.cache = cache; self.passkey = passkey
        self.push = push; self.memoirePush = memoirePush; self.rpId = rpId; self.appId = appId
        self.nomAppareil = nomAppareil
    }

    public func connexionPasskey(email: String) async throws -> EtatConnexion {
        try await terminerPasskey(try await client.passkeyLoginStart(email: email))
    }

    public func connexionMotDePasse(email: String, motDePasse: String) async throws -> EtatConnexion {
        let r = try await client.login(email: email, motDePasse: motDePasse)
        if r.mfaRequired {
            guard let defi = r.passkey else { throw ErreurApi.format }
            return .secondFacteur(defi)
        }
        guard let s = r.session else { throw ErreurApi.format }
        return try await ouvrir(s.token)
    }

    /// Signature d'un défi passkey du serveur hors connexion (mandat SEPA) : mêmes contrôles de domaine que la connexion.
    public func signerDefi(_ options: JSONValue) async throws -> [String: Any] {
        let demande = try PasskeyPont.demandeConnexion(options, rpIdAttendu: rpId)
        return PasskeyPont.assertionPourServeur(try await passkey.signer(demande))
    }

    public func terminerPasskey(_ defi: PasskeyChallenge) async throws -> EtatConnexion {
        let demande = try PasskeyPont.demandeConnexion(defi.options, rpIdAttendu: rpId)
        let assertion = try await passkey.signer(demande)
        let s = try await client.passkeyLoginFinish(token: defi.token, credential: PasskeyPont.assertionPourServeur(assertion))
        return try await ouvrir(s.token)
    }

    public func reprendre() async throws -> EtatConnexion {
        guard coffre.lire() != nil else { return .deconnecte }
        do {
            return try await charger()
        } catch ErreurApi.nonAuthentifie {
            oublier()
            return .deconnecte
        }
    }

    public func enrolerPasskey(motDePasse: String, nom: String) async throws {
        let defi = try await client.passkeyRegisterStart()
        let demande = try PasskeyPont.demandeEnrolement(defi.options, rpIdAttendu: rpId)
        let r = try await passkey.creer(demande)
        let credential = PasskeyPont.attestationPourServeur(credentialId: r.credentialId, attestationObject: r.attestationObject, clientDataJSON: r.clientDataJSON)
        try await client.passkeyRegisterFinish(token: defi.token, credential: credential, nom: nom, motDePasse: motDePasse)
    }

    public func deconnexion() async {
        // DS4 : désinscription du jeton de notification d'abord (la révocation de session la coupe aussi, DS1).
        if let id = memoirePush.lire() { try? await client.desinscrirePush(id) }
        // Hors ligne : on oublie quand même le jeton localement.
        try? await client.logout()
        oublier()
    }

    public func oublier() {
        coffre.effacer()
        cache.toutEffacer()
        memoirePush.effacer()
    }

    /// Ré-inscrit l'appareil : jeton renouvelé par Apple, ou retour dans l'appli (le serveur n'envoie qu'aux appareils vus
    /// récemment). Au mieux : sans session, le serveur refuse et rien ne change.
    public func actualiserPush() async {
        guard coffre.lire() != nil, let j = await push.jetonAppareil() else { return }
        if let inscription = try? await client.enregistrerPush(plateforme: push.plateforme, jeton: j, appId: appId) {
            memoirePush.ecrire(inscription.id)
        }
    }

    private func ouvrir(_ jeton: String) async throws -> EtatConnexion {
        coffre.ecrire(jeton)
        let etat = try await charger()
        if let j = await push.jetonAppareil() {
            if let inscription = try? await client.enregistrerPush(plateforme: push.plateforme, jeton: j, appId: appId) {
                memoirePush.ecrire(inscription.id)
            }
        }
        await lierAppareil()
        return etat
    }

    /// MB4c : lie la clé de l'appareil à la session. Au mieux : sans lien, seuls les gestes ★ sont refusés par le serveur.
    private func lierAppareil() async {
        try? await client.enrolerAppareil(nom: nomAppareil, plateforme: "ios")
    }

    private func charger() async throws -> EtatConnexion {
        let me = try await client.me()
        var droits: [Droit] = []
        if me.portee != "enrolement" && !["parent", "eleve"].contains(me.role) {
            do { droits = try await client.mesDroits() } catch ErreurApi.interdit { droits = [] }
        }
        return .connecte(me, Capacites.espace(me: me, droits: droits))
    }
}
