package fr.scolia.mobile.core

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test

class CdiFileComptoirTest {
    private fun op(cle: String, code: String) = OperationComptoir(cle, "retour", code, null, 0)

    @Test
    fun envoie_dans_l_ordre_et_garde_ce_qui_est_incertain() = runBlocking {
        val cache = CacheMemoire()
        val file = FileComptoir(cache, { "e|moi" }) { 1_000 }
        listOf("1" to "A", "2" to "B", "3" to "C", "4" to "D").forEach { (k, c) -> file.ajouter(op(k, c)) }
        val envoyees = mutableListOf<String>()
        val etat = file.synchroniser {
            envoyees += it.code
            if (it.code == "B") throw ErreurApi.Refus(409, "exemplaire déjà prêté", null)
            if (it.code == "C") throw ErreurApi.HorsLigne(java.io.IOException())
        }
        assertEquals(listOf("A", "B", "C"), envoyees)
        assertEquals(listOf("C", "D"), etat.attente.map { it.code })
        assertEquals(listOf("B"), etat.conflits.map { it.code })
        file.oublierConflits()
        assertEquals(emptyList<ConflitComptoir>(), file.etat().conflits)
    }

    @Test
    fun les_saisies_restent_a_leur_auteur() = runBlocking {
        var qui: String? = "e|alice"
        val file = FileComptoir(CacheMemoire(), { qui }) { 1_000 }
        file.ajouter(op("1", "A"))
        file.ajouter(op("2", "B"))
        qui = null // session expirée
        assertFalse(file.ajouter(op("3", "C")))
        qui = "e|bruno"
        assertEquals(emptyList<OperationComptoir>(), file.etat().attente)
        file.synchroniser { error("rien à envoyer") }
        qui = "e|alice"
        // Le compte change pendant l'envoi : la suite attend son auteur.
        val envoyees = mutableListOf<String>()
        file.synchroniser {
            envoyees += it.code
            qui = "e|bruno"
        }
        assertEquals(listOf("A"), envoyees)
        qui = "e|alice"
        assertEquals(listOf("A", "B"), file.etat().attente.map { it.code })
    }

    @Test
    fun la_file_expire_et_le_jeton_ne_s_affiche_pas() {
        var t = 1_000L
        val file = FileComptoir(CacheMemoire(), { "e|moi" }) { t }
        file.ajouter(OperationComptoir("k", "pret", "X", "secret", t))
        assertFalse(file.etat().attente.first().toString().contains("secret"))
        t += FileComptoir.DUREE_MS
        assertEquals(emptyList<OperationComptoir>(), file.etat().attente)
    }
}
