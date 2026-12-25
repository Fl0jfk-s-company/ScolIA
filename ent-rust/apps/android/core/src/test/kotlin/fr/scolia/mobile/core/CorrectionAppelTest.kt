package fr.scolia.mobile.core

import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class CorrectionAppelTest {
    @Test
    fun les_minutes_vont_de_1_a_600() {
        assertEquals(7, CorrectionAppel.minutes(" 7 "))
        assertNull(CorrectionAppel.minutes("0"))
        assertNull(CorrectionAppel.minutes("601"))
        assertNull(CorrectionAppel.minutes("dix"))
        assertNull(CorrectionAppel.minutes(""))
    }

    @Test
    fun la_correction_porte_le_motif_et_la_version() {
        val c = CorrectionLigneBody("e1", "retard", 5, "erreur_saisie", versionBase = 3)
        val texte = Json.encodeToString(CorrectionLigneBody.serializer(), c)
        assertTrue(texte.contains("\"motif_code\":\"erreur_saisie\""))
        assertTrue(texte.contains("\"version_base\":3"))
    }

    @Test
    fun la_ligne_du_serveur_se_lit() {
        val json = Json { ignoreUnknownKeys = true }
        val a = json.decodeFromString(AppelDetail.serializer(), """{"id":"a","lignes":[{"eleve_id":"e1","etat":"retard","minutes_retard":5,"version":2,"pre_remplie":false}]}""")
        assertEquals(5, a.lignes.single().minutesRetard)
        assertEquals(2, a.lignes.single().version)
    }
}
