package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Accueil, vérification d'une carte de retrait (socle 4, A5). */
class CarteRetraitTest {
    private val code = "ABCDEFGHJKLMNPQRSTUV"

    @Test
    fun code_normalise_comme_le_serveur() {
        assertEquals(code, CarteRetrait.normaliser(" abcd-efgh jklm-npqr-stuv "))
        assertNull(CarteRetrait.normaliser("ABC"))
        assertNull(CarteRetrait.normaliser("0BCDEFGHJKLMNPQRSTUV"))
        assertNull(CarteRetrait.normaliser("https://lpnb.scolia.fr/rejoindre"))
    }

    @Test
    fun verifier_envoie_le_code_dans_le_corps_jamais_dans_l_adresse() = runTest {
        val json = """{"eleve_id":"e","eleve_nom":"Roy","eleve_prenom":"Léa","classe":"6A","personne_id":"p","personne_nom":"Roy","personne_prenom":"Ana","relation":"tante","verdict":"interdite","absent_ce_matin":true,"en_sortie":false,"prevenu":false,"acces_interdit":false}"""
        val s = FauxServeur(mapOf("POST /accueil/cartes-retrait/verifier" to ReponseHttp(200, json)))
        val c = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }).verifierCarteRetrait(code)
        assertFalse(CarteRetrait.autorisee(c))
        assertTrue(CarteRetrait.libelleVerdict(c.verdict).startsWith("Ne pas remettre"))
        assertEquals(listOf("Noté absent ce matin."), CarteRetrait.alertes(c))
        assertTrue(s.recues.single().corps!!.contains(code))
        assertFalse(s.recues.single().url.contains(code))
    }
}
