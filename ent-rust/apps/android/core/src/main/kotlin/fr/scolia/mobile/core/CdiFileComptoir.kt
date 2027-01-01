package fr.scolia.mobile.core

import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

// ---------- Comptoir du CDI hors ligne (socle 45, lot BIB9, CDI-258) ----------
// Pendant une coupure, les prêts et les retours sont gardés sur l'appareil, chiffrés, dans un magasin à part du cache de
// lecture (qu'une session expirée efface), rangés par personne et établissement, au plus trois jours. La même personne les
// retrouve en se reconnectant ; une autre ne les voit ni ne les envoie jamais. Chaque opération garde sa clé d'idempotence : la renvoyer ne prête jamais deux fois.
// Le serveur décide au moment de l'envoi ; un refus devient un conflit montré au comptoir, jamais une perte silencieuse.
// Le jeton de la carte (secret) n'est gardé que jusqu'à l'envoi du prêt et n'est jamais affiché.

@Serializable
data class OperationComptoir(
    val cle: String,
    /** `pret` ou `retour`. */
    val genre: String,
    val code: String,
    val jeton: String? = null,
    val saisiMs: Long,
) {
    override fun toString() = "OperationComptoir($genre, $code)"
}

@Serializable
data class ConflitComptoir(val genre: String, val code: String, val message: String)

@Serializable
data class EtatFileComptoir(
    val attente: List<OperationComptoir> = emptyList(),
    val conflits: List<ConflitComptoir> = emptyList(),
)

class FileComptoir(
    private val magasin: Cache,
    /** `établissement|personne` connectée ; nul hors session. */
    private val proprietaire: () -> String?,
    private val maintenant: () -> Long = System::currentTimeMillis,
) {
    private fun cle(): String? = proprietaire()?.let { "$CLE|$it" }

    private val json = Json { ignoreUnknownKeys = true }
    private val envoi = Mutex()

    @Synchronized
    fun etat(): EtatFileComptoir {
        val c = cle() ?: return EtatFileComptoir()
        val e = magasin.lire(c) ?: return EtatFileComptoir()
        if (e.echue(maintenant())) {
            magasin.effacer(c)
            return EtatFileComptoir()
        }
        return try {
            json.decodeFromString(EtatFileComptoir.serializer(), e.json)
        } catch (x: Exception) {
            EtatFileComptoir()
        }
    }

    @Synchronized
    private fun garder(etat: EtatFileComptoir) {
        val c = cle() ?: return
        if (etat.attente.isEmpty() && etat.conflits.isEmpty()) {
            magasin.effacer(c)
            return
        }
        val t = maintenant()
        proprietaire()?.let { ProprietairesSaisies.ajouter(magasin, it, t) }
        magasin.ecrire(c, EntreeCache(json.encodeToString(EtatFileComptoir.serializer(), etat), t, t + DUREE_MS, DUREE_MS))
    }

    /** `false` : la file est pleine, rien n'a été gardé. */
    @Synchronized
    fun ajouter(op: OperationComptoir): Boolean {
        val e = etat()
        if (cle() == null || e.attente.size >= MAXIMUM) return false
        garder(e.copy(attente = e.attente + op))
        return true
    }

    @Synchronized
    private fun retirer(cle: String, conflit: ConflitComptoir?) {
        val e = etat()
        garder(EtatFileComptoir(e.attente.filter { it.cle != cle }, e.conflits + listOfNotNull(conflit)))
    }

    @Synchronized
    fun oublierConflits() = garder(etat().copy(conflits = emptyList()))

    /** Déconnexion voulue par la personne : ses saisies sont supprimées. */
    @Synchronized
    fun abandonner() {
        cle()?.let { magasin.effacer(it) }
    }

    /** Établissement retiré ou effacement ordonné : tout le magasin. */
    @Synchronized
    fun toutEffacer() = magasin.toutEffacer()

    @Synchronized
    fun purger() = magasin.purgerEchues(maintenant())

    /** Envoie dans l'ordre de saisie ; s'arrête à la première issue incertaine (réseau), qui reste en attente. */
    suspend fun synchroniser(envoyer: suspend (OperationComptoir) -> Unit): EtatFileComptoir = envoi.withLock {
        val qui = proprietaire() ?: return@withLock EtatFileComptoir()
        for (op in etat().attente) {
            // Un changement de compte en cours d'envoi arrête tout : rien ne part sous le nom d'un autre.
            if (proprietaire() != qui) break
            try {
                envoyer(op)
                retirer(op.cle, null)
            } catch (x: ErreurApi.NonAuthentifie) {
                throw x
            } catch (x: ErreurApi.AppliTropAncienne) {
                throw x
            } catch (x: ErreurApi) {
                if (ClesIntention.incertaine(x)) break
                retirer(op.cle, ConflitComptoir(op.genre, op.code, x.message ?: "Refusé par le serveur."))
            }
        }
        etat()
    }

    companion object {
        internal const val CLE = "cdi.comptoir.journal"
        const val MAXIMUM = 200
        const val DUREE_MS: Long = 3L * 24 * 60 * 60 * 1000

        fun libelle(op: OperationComptoir) = (if (op.genre == "pret") "Prêt" else "Retour") + " de ${op.code}"

        fun libelleConflit(c: ConflitComptoir) = (if (c.genre == "pret") "Prêt" else "Retour") + " de ${c.code} : ${c.message}"
    }
}

/** Envoi d'une opération gardée, avec la clé d'origine. */
suspend fun ApiClient.envoyerOperationComptoir(op: OperationComptoir) {
    if (op.genre == "pret") ouvrirPretCdi(OuvrirPretCdiBody(op.jeton.orEmpty(), op.code), op.cle) else retourCdi(op.code, op.cle)
}
