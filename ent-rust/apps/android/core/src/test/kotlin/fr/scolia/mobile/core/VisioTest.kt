package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** « Aujourd'hui en visio » (socle 33, VI9). */
class VisioTest {
    private val uuid = "00000000-0000-0000-0000-000000000001"
    private fun p(admis: Boolean, role: String = "participant", invite: Boolean = false) = ParticipantSalle("p", "Paul", role, invite, admis)

    @Test
    fun attente_et_presents_separes() {
        val l = listOf(p(true, "hote"), p(false))
        assertEquals(listOf(l[1]), Visio.enAttente(l))
        assertEquals(listOf(l[0]), Visio.presents(l))
        assertEquals("Paul (hôte)", Visio.libelleParticipant(l[0]))
        assertEquals("Paul, sans compte", Visio.libelleParticipant(p(false, invite = true)))
        assertTrue(Visio.estHote("cohote"))
        assertFalse(Visio.estHote("participant"))
        assertFalse(Visio.estHote(null))
    }

    @Test
    fun la_famille_attendue_nomme_le_rendez_vous() {
        val s = SalleDuJour("rdv", "c1", "2026-12-28T17:00:00Z", "2026-12-28T17:15:00Z", true)
        val c = CreneauEnseignant("c1", "Lina", "Durand", "Paul Durand")
        assertEquals("Paul Durand, au sujet de Lina Durand", Visio.libelle(s, listOf(c)))
        assertEquals("Famille de Lina Durand", Visio.avecQui(c.copy(responsableNom = null)))
        assertEquals("Famille", Visio.avecQui(CreneauEnseignant("c1")))
        assertEquals("Rendez-vous", Visio.libelle(s, emptyList()))
    }

    @Test
    fun un_refus_dit_ce_qui_etait_demande() {
        val e = ErreurApi.Introuvable("introuvable")
        assertEquals(Visio.APPEL_IMPOSSIBLE, Visio.messageErreur(SourceVisio.Appeler(uuid), e))
        assertEquals(Visio.APPEL_INDISPONIBLE, Visio.messageErreur(SourceVisio.Decrocher(uuid), e))
        assertEquals(Visio.SALLE_INTROUVABLE, Visio.messageErreur(SourceVisio.Salle("seance", uuid), e))
    }

    @Test
    fun appeler_demande_le_droit() {
        val me = Me("u", "x@y.fr", "e", "professeur", null, 1, "complete", "passkey", "mobile", false)
        assertFalse(Capacites.espacePour(me, emptyList()).appelle)
        assertTrue(Capacites.espacePour(me, listOf(Droit("visio.appeler", "etablissement"))).appelle)
        assertFalse(Capacites.espacePour(me.copy(role = "parent"), listOf(Droit("visio.appeler", "etablissement"))).appelle)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "visio",
            mapOf(
                "du_jour" to { c -> c.visioDuJour() },
                "entrants" to { c -> c.visioAppelsEntrants() },
                "entree_attente" to { c -> c.visioEntrer(SourceVisio.Salle("seance", uuid)) },
                "entree_admis" to { c -> c.visioEntrer(SourceVisio.Salle("seance", uuid)) },
                "etat" to { c -> c.visioEtat(uuid) },
                "creneaux_enseignant" to { c -> c.visioMesCreneaux() },
            ),
        )
    }
}
