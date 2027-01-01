#if os(iOS)
import AuthenticationServices
import CryptoKit
import Foundation
import LocalAuthentication
import ScolIACore
import Security
import UIKit

/// Jeton au Keychain : `WhenUnlockedThisDeviceOnly` (ni sauvegarde iCloud, ni migration
/// vers un autre appareil). Un élément par établissement rattaché.
public final class CoffreKeychain: CoffreJeton, @unchecked Sendable {
    private let compte: String
    private let service = "fr.scolia.mobile.jeton"

    public init(etablissement: String) { compte = etablissement }

    private var requete: [String: Any] {
        [kSecClass as String: kSecClassGenericPassword,
         kSecAttrService as String: service,
         kSecAttrAccount as String: compte]
    }

    public func lire() -> String? {
        var q = requete
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var res: AnyObject?
        guard SecItemCopyMatching(q as CFDictionary, &res) == errSecSuccess, let d = res as? Data else { return nil }
        return String(data: d, encoding: .utf8)
    }

    public func ecrire(_ jeton: String) {
        effacer()
        var q = requete
        q[kSecValueData as String] = Data(jeton.utf8)
        q[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
        // Échec improbable (Keychain indisponible) : la requête suivante répondra « session absente ».
        let statut = SecItemAdd(q as CFDictionary, nil)
        assert(statut == errSecSuccess, "Keychain : écriture refusée (\(statut))")
    }

    public func effacer() { SecItemDelete(requete as CFDictionary) }

    /// Efface les jetons de tous les établissements (premier lancement après installation).
    public static func toutEffacer() {
        SecItemDelete([kSecClass as String: kSecClassGenericPassword,
                       kSecAttrService as String: "fr.scolia.mobile.jeton"] as CFDictionary)
    }
}

/// Cache hors ligne : fichiers en protection `complete` (illisibles appareil verrouillé),
/// exclus de la sauvegarde ; noms de fichiers hachés.
public final class CacheFichiers: Cache, @unchecked Sendable {
    private let dossier: URL

    public init(nom: String = "cache_lecture") {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        var d = base.appendingPathComponent(nom, isDirectory: true)
        try? FileManager.default.createDirectory(at: d, withIntermediateDirectories: true,
                                                 attributes: [.protectionKey: FileProtectionType.complete])
        var v = URLResourceValues()
        v.isExcludedFromBackup = true
        try? d.setResourceValues(v)
        dossier = d
    }

    private func fichier(_ cle: String) -> URL {
        let h = SHA256.hash(data: Data(cle.utf8)).map { String(format: "%02x", $0) }.joined()
        return dossier.appendingPathComponent(h)
    }

    public func lire(_ cle: String) -> EntreeCache? {
        guard let d = try? Data(contentsOf: fichier(cle)) else { return nil }
        guard let e = try? JSONDecoder().decode(EntreeCache.self, from: d) else {
            effacer(cle) // ancien format (sans date de fin, DA1) ou illisible : jamais servi
            return nil
        }
        return e
    }

    public func ecrire(_ cle: String, _ entree: EntreeCache) {
        guard let d = try? JSONEncoder().encode(entree) else { return }
        try? d.write(to: fichier(cle), options: [.atomic, .completeFileProtection])
    }

    public func effacer(_ cle: String) { try? FileManager.default.removeItem(at: fichier(cle)) }

    /// DA1 : efface les entrées échues, et celles d'un ancien format (sans date de fin) ou illisibles.
    public func purgerEchues(_ maintenant: Date) {
        let fichiers = (try? FileManager.default.contentsOfDirectory(at: dossier, includingPropertiesForKeys: nil)) ?? []
        for f in fichiers {
            let e = (try? Data(contentsOf: f)).flatMap { try? JSONDecoder().decode(EntreeCache.self, from: $0) }
            if e == nil || e!.echue(maintenant) { try? FileManager.default.removeItem(at: f) }
        }
    }

    public func toutEffacer() {
        let fichiers = (try? FileManager.default.contentsOfDirectory(at: dossier, includingPropertiesForKeys: nil)) ?? []
        fichiers.forEach { try? FileManager.default.removeItem(at: $0) }
    }
}

/// Identifiant de l'inscription de notification par établissement (non secret : ce n'est pas le jeton).
public final class MemoirePushDefauts: MemoirePush, @unchecked Sendable {
    private let cle: String
    public init(etablissement: String) {
        cle = "push." + SHA256.hash(data: Data(etablissement.utf8)).map { String(format: "%02x", $0) }.joined()
    }
    public func lire() -> String? { UserDefaults.standard.string(forKey: cle) }
    public func ecrire(_ id: String) { UserDefaults.standard.set(id, forKey: cle) }
    public func effacer() { UserDefaults.standard.removeObject(forKey: cle) }
}

/// Déverrouillage Face ID / Touch ID / code (D-011).
public enum Verrou {
    public static let delai: TimeInterval = 5 * 60

    public static func deverrouiller() async -> Bool {
        let ctx = LAContext()
        var err: NSError?
        guard ctx.canEvaluatePolicy(.deviceOwnerAuthentication, error: &err) else {
            // Seul cas laissé ouvert : aucun code configuré sur l'appareil (jeton toujours au Keychain).
            return err?.code == LAError.passcodeNotSet.rawValue
        }
        return (try? await ctx.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: "Déverrouiller ScolIA")) ?? false
    }

    /// M5 (MB1) : vrai si l'appareil n'a aucun code (le verrou de l'appli ne peut alors rien protéger).
    public static func appareilSansCode() -> Bool {
        var err: NSError?
        let ok = LAContext().canEvaluatePolicy(.deviceOwnerAuthentication, error: &err)
        return !ok && err?.code == LAError.passcodeNotSet.rawValue
    }
}

/// Passkeys natives. Le domaine `scolia.fr` doit être déclaré dans les entitlements
/// (`webcredentials:scolia.fr`) et servir `/.well-known/apple-app-site-association`.
public final class PasskeyApple: NSObject, AuthentificateurPasskey, ASAuthorizationControllerDelegate,
    ASAuthorizationControllerPresentationContextProviding, @unchecked Sendable {
    public enum Erreur: LocalizedError {
        case annulee, echec(String)
        public var errorDescription: String? {
            switch self {
            case .annulee: return "Connexion par passkey annulée."
            case .echec(let m): return m
            }
        }
    }

    private var suite: CheckedContinuation<ASAuthorization, Error>?
    /// Retenu pendant la requête : sans référence forte, les délégués ne sont pas appelés.
    private var controleur: ASAuthorizationController?

    public override init() {}

    @MainActor
    private func executer(_ requete: ASAuthorizationRequest) async throws -> ASAuthorization {
        guard suite == nil else { throw Erreur.echec("Une demande de passkey est déjà en cours.") }
        return try await withCheckedThrowingContinuation { cont in
            suite = cont
            let c = ASAuthorizationController(authorizationRequests: [requete])
            c.delegate = self
            c.presentationContextProvider = self
            controleur = c
            c.performRequests()
        }
    }

    public func signer(_ d: PasskeyPont.DemandeAssertion) async throws -> PasskeyPont.Assertion {
        let fournisseur = ASAuthorizationPlatformPublicKeyCredentialProvider(relyingPartyIdentifier: d.rpId)
        let req = fournisseur.createCredentialAssertionRequest(challenge: d.challenge)
        req.allowedCredentials = d.credentialIds.map { ASAuthorizationPlatformPublicKeyCredentialDescriptor(credentialID: $0) }
        req.userVerificationPreference = d.verificationRequise ? .required : .preferred
        let auth = try await executer(req)
        guard let a = auth.credential as? ASAuthorizationPlatformPublicKeyCredentialAssertion else {
            throw Erreur.echec("Réponse passkey inattendue.")
        }
        return PasskeyPont.Assertion(credentialId: a.credentialID, authenticatorData: a.rawAuthenticatorData,
                                     clientDataJSON: a.rawClientDataJSON, signature: a.signature, userHandle: a.userID)
    }

    public func creer(_ d: PasskeyPont.DemandeCreation) async throws -> (credentialId: Data, attestationObject: Data, clientDataJSON: Data) {
        let fournisseur = ASAuthorizationPlatformPublicKeyCredentialProvider(relyingPartyIdentifier: d.rpId)
        let req = fournisseur.createCredentialRegistrationRequest(challenge: d.challenge, name: d.nom, userID: d.userId)
        let auth = try await executer(req)
        guard let r = auth.credential as? ASAuthorizationPlatformPublicKeyCredentialRegistration,
              let att = r.rawAttestationObject else {
            throw Erreur.echec("Création de passkey impossible.")
        }
        return (r.credentialID, att, r.rawClientDataJSON)
    }

    public func authorizationController(controller: ASAuthorizationController, didCompleteWithAuthorization authorization: ASAuthorization) {
        suite?.resume(returning: authorization)
        suite = nil
        controleur = nil
    }

    public func authorizationController(controller: ASAuthorizationController, didCompleteWithError error: Error) {
        if let e = error as? ASAuthorizationError, e.code == .canceled {
            suite?.resume(throwing: Erreur.annulee)
        } else {
            suite?.resume(throwing: Erreur.echec("Passkey indisponible : \(error.localizedDescription)"))
        }
        suite = nil
        controleur = nil
    }

    public func presentationAnchor(for controller: ASAuthorizationController) -> ASPresentationAnchor {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        return scenes.flatMap(\.windows).first(where: \.isKeyWindow) ?? ASPresentationAnchor()
    }
}

/// MB4c : clé d'appareil ECDSA P-256 dans la Secure Enclave, **non exportable** et **liée à la présence du titulaire** :
/// chaque signature exige Face ID / Touch ID ou le code de l'appareil (`.userPresence`). Un jeton volé sans
/// l'appareil ne peut donc pas faire de geste ★. La signature rendue est l'ASN.1 DER attendue par le serveur.
/// Sans Secure Enclave (simulateur), aucune clé n'est créée : les gestes ★ sont refusés par le serveur en production.
public final class SignataireSecureEnclave: SignataireAppareil, @unchecked Sendable {
    private let service = "fr.scolia.mobile.appareil"
    private let compte = "cle"

    public init() {}

    private var requete: [String: Any] {
        [kSecClass as String: kSecClassGenericPassword,
         kSecAttrService as String: service,
         kSecAttrAccount as String: compte]
    }

    private func donneesCle() -> Data? {
        var q = requete
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var res: AnyObject?
        guard SecItemCopyMatching(q as CFDictionary, &res) == errSecSuccess else { return nil }
        return res as? Data
    }

    private func cle(contexte: LAContext? = nil) -> SecureEnclave.P256.Signing.PrivateKey? {
        guard let d = donneesCle() else { return nil }
        return try? SecureEnclave.P256.Signing.PrivateKey(dataRepresentation: d, authenticationContext: contexte)
    }

    private static func b64url(_ d: Data) -> String {
        d.base64EncodedString().replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
    }

    public func clePublique() -> String? {
        cle().map { Self.b64url($0.publicKey.x963Representation) } // 0x04 ‖ X ‖ Y : 65 octets
    }

    public func creerCle() throws -> String {
        guard SecureEnclave.isAvailable else { throw ErreurApi.format }
        SecItemDelete(requete as CFDictionary)
        var err: Unmanaged<CFError>?
        guard let acces = SecAccessControlCreateWithFlags(
            nil, kSecAttrAccessibleWhenPasscodeSetThisDeviceOnly, [.privateKeyUsage, .userPresence], &err
        ) else { throw ErreurApi.format }
        let privee = try SecureEnclave.P256.Signing.PrivateKey(accessControl: acces)
        var q = requete
        q[kSecValueData as String] = privee.dataRepresentation
        q[kSecAttrAccessible as String] = kSecAttrAccessibleWhenPasscodeSetThisDeviceOnly
        guard SecItemAdd(q as CFDictionary, nil) == errSecSuccess else { throw ErreurApi.format }
        return Self.b64url(privee.publicKey.x963Representation)
    }

    public func signer(_ message: Data, presence: Bool) async -> Data? {
        let contexte = LAContext()
        contexte.localizedReason = presence ? "Confirmer cette action" : "Associer cet appareil"
        // La Secure Enclave affiche elle-même l'invite à la signature : on sort du fil appelant.
        return await Task.detached { [self] in
            guard let k = cle(contexte: contexte) else { return nil }
            return try? k.signature(for: message).derRepresentation
        }.value
    }

    public func effacer() {
        SecItemDelete(requete as CFDictionary)
        SecItemDelete(requeteCourante as CFDictionary)
    }

    // MB4 : clé courante de la Secure Enclave, sans présence à l'usage (elle signe chaque requête).
    private var requeteCourante: [String: Any] {
        [kSecClass as String: kSecClassGenericPassword,
         kSecAttrService as String: service,
         kSecAttrAccount as String: "cle-courante"]
    }

    private func courante() -> SecureEnclave.P256.Signing.PrivateKey? {
        var q = requeteCourante
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var res: AnyObject?
        guard SecItemCopyMatching(q as CFDictionary, &res) == errSecSuccess, let d = res as? Data else { return nil }
        return try? SecureEnclave.P256.Signing.PrivateKey(dataRepresentation: d)
    }

    public func cleCourante() -> String? {
        if let k = courante() { return Self.b64url(k.publicKey.x963Representation) }
        var err: Unmanaged<CFError>?
        guard SecureEnclave.isAvailable,
              let acces = SecAccessControlCreateWithFlags(nil, kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
                                                          [.privateKeyUsage], &err),
              let privee = try? SecureEnclave.P256.Signing.PrivateKey(accessControl: acces) else { return nil }
        SecItemDelete(requeteCourante as CFDictionary)
        var q = requeteCourante
        q[kSecValueData as String] = privee.dataRepresentation
        q[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        guard SecItemAdd(q as CFDictionary, nil) == errSecSuccess else { return nil }
        return Self.b64url(privee.publicKey.x963Representation)
    }

    public func signerCourant(_ message: Data) -> Data? {
        courante().flatMap { try? $0.signature(for: message).derRepresentation }
    }

    public func verrouConfigure() -> Bool {
        LAContext().canEvaluatePolicy(.deviceOwnerAuthentication, error: nil)
    }
}
#endif
