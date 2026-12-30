package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.time.Instant
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Visioconférence d'un rendez-vous (socle 33, VI1c). */
class VisioRdvTest {
    private fun creneau(etat: String = "reserve_par_moi") = CreneauVu("c1", "2026-12-21T17:00:00Z", "2026-12-21T17:15:00Z", etat, enVisio = true)

    @Test
    fun bouton_propose_pour_un_creneau_en_visio_et_pas_pour_un_creneau_sur_place() {
        val pendant = Instant.parse("2026-12-21T17:05:00Z")
        assertTrue(VisioRdv.rejoignable(creneau(), pendant))
        assertFalse(VisioRdv.rejoignable(creneau().copy(enVisio = false), pendant))
    }

    @Test
    fun bouton_rejoindre_dans_la_fenetre_de_mon_rendez_vous() {
        assertFalse(VisioRdv.rejoignable(creneau(), Instant.parse("2026-12-21T16:49:59Z"), salleOuvrable = true))
        assertTrue(VisioRdv.rejoignable(creneau(), Instant.parse("2026-12-21T16:50:00Z"), salleOuvrable = true))
        assertTrue(VisioRdv.rejoignable(creneau(), Instant.parse("2026-12-21T17:10:00Z"), salleOuvrable = true))
        assertTrue(VisioRdv.rejoignable(creneau(), Instant.parse("2026-12-21T17:29:59Z"), salleOuvrable = true))
        assertFalse(VisioRdv.rejoignable(creneau(), Instant.parse("2026-12-21T17:30:00Z"), salleOuvrable = true))
        assertFalse(VisioRdv.rejoignable(creneau("libre"), Instant.parse("2026-12-21T17:05:00Z"), salleOuvrable = true))
        assertFalse(VisioRdv.rejoignable(creneau("reserve_pour_cet_enfant"), Instant.parse("2026-12-21T17:05:00Z"), salleOuvrable = true))
        assertFalse(VisioRdv.rejoignable(creneau().copy(debut = "illisible"), Instant.parse("2026-12-21T17:05:00Z"), salleOuvrable = true))
    }

    @Test
    fun adresse_chiffree_obligatoire() {
        assertTrue(VisioRdv.adresseAcceptable("wss://visio.scolia.fr"))
        assertFalse(VisioRdv.adresseAcceptable("ws://visio.scolia.fr"))
        assertFalse(VisioRdv.adresseAcceptable("https://visio.scolia.fr"))
        assertFalse(VisioRdv.adresseAcceptable("wss://"))
        assertFalse(VisioRdv.adresseAcceptable(null))
    }

    @Test
    fun issue_selon_la_reponse_du_serveur() {
        assertEquals(VisioRdv.Issue.EnAttente, VisioRdv.issue(EntreeVisio("attente")))
        assertEquals(VisioRdv.Issue.Entree("wss://v.fr", "jt"), VisioRdv.issue(EntreeVisio("admis", "wss://v.fr", "s", "jt")))
        assertEquals(VisioRdv.Issue.Refus(VisioRdv.MESSAGE_ADRESSE_REFUSEE), VisioRdv.issue(EntreeVisio("admis", "ws://v.fr", "s", "jt")))
        assertEquals(VisioRdv.Issue.Refus(VisioRdv.MESSAGE_INDISPONIBLE), VisioRdv.issue(EntreeVisio("admis", "wss://v.fr", "s", "")))
        assertEquals(VisioRdv.Issue.Refus(VisioRdv.MESSAGE_INDISPONIBLE), VisioRdv.issue(EntreeVisio("autre")))
        assertEquals("EntreeVisio(admis)", EntreeVisio("admis", "wss://v.fr", "s", "secret").toString(), "le jeton n'est jamais journalisé")
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "visio_rdv",
            mapOf(
                "attente" to { c -> c.rejoindreVisio("00000000-0000-0000-0000-000000000001") },
                "admis" to { c -> c.rejoindreVisio("00000000-0000-0000-0000-000000000001") },
            ),
        )
    }
}
