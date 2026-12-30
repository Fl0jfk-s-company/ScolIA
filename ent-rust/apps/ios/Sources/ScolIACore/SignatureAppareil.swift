import Foundation

/// Socle 11, MB4c : signature d'appareil des requêtes (`X-ScolIA-Signature`, conception §5.2, R-MO48).
/// Miroir exact de `ent-api/src/mobile_signature.rs` (serveur) et de la version Android :
///
///     X-ScolIA-Signature: v1; t=<secondes Unix>; p=<0|1>; s=<signature ECDSA P-256/SHA-256 DER, base64url sans remplissage>
///
/// Message signé (UTF-8, séparé par `\n`, sans `\n` final) : `SCOLIA-SIG-1`, MÉTHODE, chemin+requête tels qu'envoyés,
/// SHA-256 hexadécimal du corps, `Idempotency-Key` (ou `-`), `t`, `p`.
public protocol SignataireAppareil: Sendable {
    /// Clé publique de l'appareil (point non compressé P-256, 65 octets, base64url sans remplissage), si une clé existe.
    func clePublique() -> String?
    /// Crée une nouvelle paire de clés non exportable (remplace l'ancienne) et rend la clé publique.
    func creerCle() throws -> String
    /// Signe `message` (ASN.1 DER). Si `presence`, le titulaire doit se présenter (biométrie ou code) pour ce geste ;
    /// `nil` s'il refuse ou si aucune clé n'existe.
    func signer(_ message: Data, presence: Bool) async -> Data?
    /// Efface la clé (déconnexion, appareil révoqué).
    func effacer()
    /// Clé publique de la clé **courante** (sans présence du titulaire), créée au besoin : elle signe chaque requête sans
    /// rien demander à la personne.
    func cleCourante() -> String?
    /// Signe avec la clé courante ; `nil` tant qu'elle n'existe pas.
    func signerCourant(_ message: Data) -> Data?
    /// L'appareil a-t-il un verrou d'écran (condition de la session longue, R-MO9) ?
    func verrouConfigure() -> Bool
}

public extension SignataireAppareil {
    func cleCourante() -> String? { nil }
    func signerCourant(_ message: Data) -> Data? { nil }
    func verrouConfigure() -> Bool { false }
}

public enum SignatureAppareil {
    public static let enTete = "X-ScolIA-Signature"
    public static let cheminEnrolement = "/mobile/appareils"
    private static let prefixe = "SCOLIA-SIG-1"

    /// Gabarits des gestes ★ (`*` = un segment, `**` = au moins un segment) ; **même liste que le serveur** (`GESTES_SENSIBLES`).
    public static let gestesSensibles = [
        "/comptabilite/achats/lots/*/valider",
        "/comptabilite/achats/paiements/**",
        "/comptabilite/achats/demandes/*/valider",
        "/comptabilite/ecritures/valider",
        "/comptabilite/fournisseurs/iban/**",
        "/comptabilite/fournisseurs/*/iban",
        "/comptabilite/fournisseurs/fusions/**",
        "/comptabilite/fournisseurs/*/fusionner",
        "/comptabilite/achats/factures/*/bon-a-payer",
        "/comptabilite/notes-frais/*/valider",
        "/comptabilite/notes-frais/*/comptabiliser",
        "/comptabilite/notes-frais/*/regler",
        "/comptabilite/regies/depenses/*/valider",
        "/comptabilite/regies/depenses/*/regulariser",
        "/comptabilite/regies/*/avance",
        "/comptabilite/regies/*/reconstitution",
        "/comptabilite/regies/*/restitution",
        "/comptabilite/pieces/*/valider",
        "/comptabilite/exercices/*/cloturer",
        "/comptabilite/exercices/*/sceller",
        "/finances/factures/*/avoir",
        "/rh/salaries/*/iban",
        "/rh/iban-demandes",
        "/rh/iban-demandes/*/decision",
        "/paiements/mandats/**",
        "/finances/foyers/*/mode-paiement",
        "/finances/paiement-en-ligne",
        "/rgpd/demandes/*/effacement/validation",
        "/assiduite/mois/*/arreter",
        "/eva/v8/periodes/*/arreter",
        "/inscriptions/dossiers/*/valider",
        "/bourses/campagnes/*/cloture",
        "/paie/**",
    ]

    private static let ecritures: Set<String> = ["POST", "PUT", "PATCH", "DELETE"]

    private static func segments(_ s: String) -> [Substring] {
        s.split(separator: "/", omittingEmptySubsequences: true)
    }

    private static func gabaritOk(_ gabarit: String, _ chemin: String) -> Bool {
        let g = segments(gabarit), c = segments(chemin)
        for (i, seg) in g.enumerated() {
            if seg == "**" { return c.count > i }
            guard i < c.count else { return false }
            if seg != "*" && seg != c[i] { return false }
        }
        return g.count == c.count
    }

    /// `chemin` : avec ou sans chaîne de requête.
    public static func estGesteSensible(methode: String, chemin: String) -> Bool {
        let p = String(chemin.split(separator: "?", maxSplits: 1, omittingEmptySubsequences: false).first ?? "")
        return ecritures.contains(methode.uppercased()) && gestesSensibles.contains { gabaritOk($0, p) }
    }

    public static func message(methode: String, cheminEtRequete: String, corps: Data, cleIdempotence: String?,
                               instant: Int64, presence: Bool) -> Data {
        let idem = (cleIdempotence?.isEmpty == false) ? cleIdempotence! : "-"
        let lignes = [prefixe, methode.uppercased(), cheminEtRequete, Sha256.hex(corps), idem, String(instant), presence ? "1" : "0"]
        return Data(lignes.joined(separator: "\n").utf8)
    }

    public static func valeurEnTete(instant: Int64, presence: Bool, signature: Data) -> String {
        let b64 = signature.base64EncodedString()
            .replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
        return "v1; t=\(instant); p=\(presence ? 1 : 0); s=\(b64)"
    }
}

/// SHA-256 (FIPS 180-4) en Swift pur : le cœur reste en Foundation seul (il se teste sous Linux).
enum Sha256 {
    private static let k: [UInt32] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ]

    private static func rotd(_ x: UInt32, _ n: UInt32) -> UInt32 { (x >> n) | (x << (32 - n)) }

    static func hex(_ donnees: Data) -> String {
        var h: [UInt32] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19]
        var m = [UInt8](donnees)
        let bits = UInt64(m.count) * 8
        m.append(0x80)
        while m.count % 64 != 56 { m.append(0) }
        for i in (0..<8).reversed() { m.append(UInt8((bits >> (UInt64(i) * 8)) & 0xff)) }
        for bloc in stride(from: 0, to: m.count, by: 64) {
            var w = [UInt32](repeating: 0, count: 64)
            for i in 0..<16 {
                let o = bloc + i * 4
                w[i] = UInt32(m[o]) << 24 | UInt32(m[o + 1]) << 16 | UInt32(m[o + 2]) << 8 | UInt32(m[o + 3])
            }
            for i in 16..<64 {
                let s0 = rotd(w[i - 15], 7) ^ rotd(w[i - 15], 18) ^ (w[i - 15] >> 3)
                let s1 = rotd(w[i - 2], 17) ^ rotd(w[i - 2], 19) ^ (w[i - 2] >> 10)
                w[i] = w[i - 16] &+ s0 &+ w[i - 7] &+ s1
            }
            var (a, b, c, d, e, f, g, hh) = (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7])
            for i in 0..<64 {
                let s1 = rotd(e, 6) ^ rotd(e, 11) ^ rotd(e, 25)
                let ch = (e & f) ^ (~e & g)
                let t1 = hh &+ s1 &+ ch &+ k[i] &+ w[i]
                let s0 = rotd(a, 2) ^ rotd(a, 13) ^ rotd(a, 22)
                let maj = (a & b) ^ (a & c) ^ (b & c)
                let t2 = s0 &+ maj
                hh = g; g = f; f = e; e = d &+ t1; d = c; c = b; b = a; a = t1 &+ t2
            }
            h[0] = h[0] &+ a; h[1] = h[1] &+ b; h[2] = h[2] &+ c; h[3] = h[3] &+ d
            h[4] = h[4] &+ e; h[5] = h[5] &+ f; h[6] = h[6] &+ g; h[7] = h[7] &+ hh
        }
        return h.map { String(format: "%08x", $0) }.joined()
    }
}
