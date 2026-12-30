package fr.scolia.mobile.app.securite

import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import androidx.biometric.BiometricManager.Authenticators.BIOMETRIC_STRONG
import androidx.biometric.BiometricManager.Authenticators.DEVICE_CREDENTIAL
import androidx.biometric.BiometricPrompt
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import fr.scolia.mobile.core.SignataireAppareil
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.PrivateKey
import java.security.Signature
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import java.util.Base64
import kotlin.coroutines.resume
import kotlinx.coroutines.suspendCancellableCoroutine

/**
 * MB4c : clé d'appareil ECDSA P-256 dans l'Android Keystore (matériel sécurisé / StrongBox si disponible), **non
 * exportable** et **liée à la présence du titulaire** : chaque signature exige une biométrie forte ou le code de
 * l'appareil (BiometricPrompt avec CryptoObject). Un jeton volé sans l'appareil ne peut donc pas faire de geste ★.
 * La signature rendue est l'ASN.1 DER attendue par le serveur (`SHA256withECDSA`).
 */
class SignataireKeystore(private val activite: () -> FragmentActivity) : SignataireAppareil {
    private fun magasin() = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    private fun publiqueB64(alias: String = ALIAS): String? {
        val cert = magasin().getCertificate(alias) ?: return null
        val pt = (cert.publicKey as ECPublicKey).w
        fun oct(b: java.math.BigInteger): ByteArray {
            val t = b.toByteArray()
            return if (t.size > 32) t.copyOfRange(t.size - 32, t.size) else ByteArray(32 - t.size) + t
        }
        val point = byteArrayOf(0x04) + oct(pt.affineX) + oct(pt.affineY) // non compressé : 65 octets
        return Base64.getUrlEncoder().withoutPadding().encodeToString(point)
    }

    override fun clePublique(): String? = publiqueB64()

    override fun creerCle(): String {
        val ancien = magasin()
        if (ancien.containsAlias(ALIAS)) ancien.deleteEntry(ALIAS)
        val gen = KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, "AndroidKeyStore")
        val b = KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_SIGN)
            .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
            .setDigests(KeyProperties.DIGEST_SHA256)
            .setUserAuthenticationRequired(true)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            // Durée 0 : authentification à chaque utilisation de la clé.
            b.setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG or KeyProperties.AUTH_DEVICE_CREDENTIAL)
        } else {
            @Suppress("DEPRECATION")
            b.setUserAuthenticationValidityDurationSeconds(-1) // Android 9-10 : biométrie à chaque usage
        }
        gen.initialize(b.build())
        gen.generateKeyPair()
        return publiqueB64() ?: error("Clé d'appareil introuvable après création.")
    }

    override suspend fun signer(message: ByteArray, presence: Boolean): ByteArray? {
        val cle = magasin().getKey(ALIAS, null) as? PrivateKey ?: return null
        val sig = Signature.getInstance("SHA256withECDSA")
        try {
            sig.initSign(cle)
        } catch (e: KeyPermanentlyInvalidatedException) {
            effacer() // biométries modifiées : une clé neuve sera créée à la prochaine connexion
            return null
        } catch (e: Exception) {
            return null // clé inutilisable : le geste part sans signature et le serveur le refuse
        }
        val authentifie = suspendCancellableCoroutine<Signature?> { cont ->
            val a = activite()
            val prompt = BiometricPrompt(
                a,
                ContextCompat.getMainExecutor(a),
                object : BiometricPrompt.AuthenticationCallback() {
                    override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                        if (cont.isActive) cont.resume(result.cryptoObject?.signature)
                    }
                    override fun onAuthenticationError(errorCode: Int, errString: CharSequence) {
                        if (cont.isActive) cont.resume(null)
                    }
                },
            )
            val authentificateurs = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                BIOMETRIC_STRONG or DEVICE_CREDENTIAL
            } else {
                BIOMETRIC_STRONG
            }
            val info = BiometricPrompt.PromptInfo.Builder()
                .setTitle(if (presence) "Confirmer cette action" else "Associer cet appareil")
                .setSubtitle("Empreinte, visage ou code de l'appareil")
                .setAllowedAuthenticators(authentificateurs)
                .apply { if (authentificateurs and DEVICE_CREDENTIAL == 0) setNegativeButtonText("Annuler") }
                .build()
            cont.invokeOnCancellation { prompt.cancelAuthentication() }
            prompt.authenticate(info, BiometricPrompt.CryptoObject(sig))
        } ?: return null
        authentifie.update(message)
        return authentifie.sign()
    }

    override fun effacer() {
        val ks = magasin()
        listOf(ALIAS, ALIAS_COURANT).filter { ks.containsAlias(it) }.forEach { ks.deleteEntry(it) }
    }

    // MB4 : clé courante, non exportable mais sans authentification à l'usage (elle signe chaque requête).
    override fun cleCourante(): String? = publiqueB64(ALIAS_COURANT) ?: run {
        val gen = KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, "AndroidKeyStore")
        gen.initialize(
            KeyGenParameterSpec.Builder(ALIAS_COURANT, KeyProperties.PURPOSE_SIGN)
                .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
                .setDigests(KeyProperties.DIGEST_SHA256)
                .build(),
        )
        gen.generateKeyPair()
        publiqueB64(ALIAS_COURANT)
    }

    override fun signerCourant(message: ByteArray): ByteArray? = try {
        (magasin().getKey(ALIAS_COURANT, null) as? PrivateKey)?.let { cle ->
            Signature.getInstance("SHA256withECDSA").run { initSign(cle); update(message); sign() }
        }
    } catch (e: Exception) {
        null // clé inutilisable : la requête part sans signature, le serveur juge
    }

    override fun verrouConfigure(): Boolean =
        activite().getSystemService(android.app.KeyguardManager::class.java)?.isDeviceSecure == true

    private companion object {
        const val ALIAS = "scolia.appareil"
        const val ALIAS_COURANT = "scolia.appareil.courant"
    }
}
