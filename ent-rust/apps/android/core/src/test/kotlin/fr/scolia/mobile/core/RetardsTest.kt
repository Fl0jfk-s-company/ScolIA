package fr.scolia.mobile.core

import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Retards et billets d'entrée (socle 12, AS7a). */
class RetardsTest {
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    @Test
    fun module_pour_le_personnel_qui_peut_localiser_un_eleve() {
        val aed = Capacites.espacePour(me("aed"), listOf(Droit("localisation.poser", "etablissement")))
        assertTrue(aed.contient(RetardsModule.RETARDS))
        assertEquals(Module.PROFIL, aed.modules.last())
        assertFalse(Capacites.espacePour(me("aed"), emptyList()).contient(RetardsModule.RETARDS))
        assertFalse(Capacites.espacePour(me("parent"), listOf(Droit("localisation.poser", "etablissement"))).contient(RetardsModule.RETARDS))
        assertFalse(Capacites.espacePour(Me("u", "x@y.fr", "e", "eleve", "x1", 1, "complete", "passkey", "mobile", false), emptyList()).contient(RetardsModule.RETARDS))
    }

    @Test
    fun lecture_de_l_heure() {
        assertEquals("08:20:00", Retards.heure("08:20"))
        assertEquals("08:05:00", Retards.heure(" 8:05 "))
        assertEquals("08:20:00", Retards.heure("08h20"))
        assertNull(Retards.heure("24:00"))
        assertNull(Retards.heure("08:60"))
        assertNull(Retards.heure("huit heures"))
        assertNull(Retards.heure(""))
        assertNull(Retards.erreurHeure("08:20"))
        assertTrue(Retards.erreurHeure("x") != null)
    }

    @Test
    fun minutes_facultatives_entre_1_et_600() {
        assertNull(Retards.erreurMinutes(""))
        assertNull(Retards.erreurMinutes("15"))
        assertTrue(Retards.erreurMinutes("0") != null)
        assertTrue(Retards.erreurMinutes("601") != null)
        assertTrue(Retards.erreurMinutes("abc") != null)
        assertEquals(15, Retards.minutes("15"))
        assertNull(Retards.minutes("0"))
    }

    @Test
    fun corps_du_billet() {
        val c = Retards.corps("e1", "8:20", "transport", "")
        assertEquals("08:20:00", c.arrivee)
        assertNull(c.minutes)
        assertEquals(12, Retards.corps("e1", "8:20", "autre", "12").minutes)
        val json = Json { encodeDefaults = true }.encodeToString(BilletEntreeBody.serializer(), c)
        assertTrue(json.contains("\"eleve_id\":\"e1\"") && json.contains("\"motif_code\":\"transport\""))
    }

    @Test
    fun lecture_d_un_retard_du_serveur() {
        val r = Json { ignoreUnknownKeys = true }.decodeFromString(
            RetardMobile.serializer(),
            """{"id":"r1","eleve_id":"e1","eleve_nom":"Léa Martin","jour":"2026-12-12","arrivee":"08:20:00","minutes":20,
               "motif_code":"transport","motif_libelle":"Transport","billet":"2026-2027/0001","lot_id":null,"compte":true,
               "lignes_corrigees":1,"annule":false,"inconnu":1}""",
        )
        assertEquals("08:20 · 20 min · Transport · billet 2026-2027/0001", Retards.resume(r))
        assertEquals("Billet d'entrée 2026-2027/0001 enregistré (20 min).", Retards.confirmation(r))
    }

    @Test
    fun les_motifs_ont_un_libelle() {
        Retards.MOTIFS.forEach { assertTrue(Retards.libelleMotif(it) != it) }
    }
}
