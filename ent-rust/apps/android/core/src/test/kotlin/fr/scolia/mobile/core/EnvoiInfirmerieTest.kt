package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.time.ZoneId
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Santé (socle 34, S2) : envoyer un élève à l'infirmerie, mes envois. */
class EnvoiInfirmerieTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)
    private fun e(id: String, statut: String, envoye: String = "2027-03-08T09:00:00Z") = EnvoiSuivi("m$id", "e$id", "Léa Martin", envoye, statut)

    @Test
    fun module_pour_qui_a_le_droit_d_envoyer() {
        assertTrue(Capacites.espacePour(me("prof"), listOf(Droit("sante.envoyer", "mes_classes"))).contient(EnvoiInfirmerie.MODULE))
        assertTrue(Capacites.espacePour(me("vie_scolaire"), listOf(Droit("sante.envoyer", "etablissement"))).contient(EnvoiInfirmerie.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(EnvoiInfirmerie.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(EnvoiInfirmerie.MODULE))
        assertFalse(Capacites.espacePour(me("eleve"), emptyList()).contient(EnvoiInfirmerie.MODULE))
    }

    @Test
    fun les_envois_qui_demandent_attention_passent_en_premier() {
        val l = EnvoiInfirmerie.ordonner(listOf(e("1", "pris_en_charge"), e("2", "en_route"), e("3", "non_arrive"), e("4", "retour_en_classe", "2027-03-08T10:00:00Z")))
        assertEquals(listOf("m3", "m2", "m4", "m1"), l.map { it.mouvementId })
        assertEquals("Non arrivé : prévenir la vie scolaire", EnvoiInfirmerie.libelleStatut("non_arrive"))
    }

    @Test
    fun envoyer_envoie_l_eleve_et_l_urgence_sans_motif_avec_une_cle() = runTest {
        val rep = """{"mouvement_id":"m1","eleve_id":"e1","eleve_nom":"Léa Martin","envoye_le":"2027-03-08T09:00:00.25Z","statut":"en_route","retour_le":null}"""
        val s = FauxServeur(mapOf("POST /sante/mouvements/envois" to ReponseHttp(201, rep)))
        client(s).envoyerInfirmerie(EnvoiInfirmerieBody("e1", true), "k1")
        val r = s.recues.single()
        assertEquals("k1", r.entetes["Idempotency-Key"])
        assertTrue(r.corps!!.contains("\"eleve_id\":\"e1\"") && r.corps!!.contains("\"urgent\":true"))
        assertFalse(r.corps!!.contains("motif"), "aucun motif de santé n'est envoyé")
    }

    @Test
    fun heure_et_phrases() {
        assertEquals("09:00", EnvoiInfirmerie.heure("2027-03-08T08:00:00.123Z", ZoneId.of("Europe/Paris")))
        assertTrue(EnvoiInfirmerie.question("Léa", true).contains("urgence"))
        assertTrue(EnvoiInfirmerie.intention(EnvoiInfirmerieBody("e", true)) != EnvoiInfirmerie.intention(EnvoiInfirmerieBody("e", false)))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "envoi_infirmerie",
            mapOf(
                "mes_envois" to { c -> c.mesEnvoisInfirmerie() },
                "envoyer" to { c -> c.envoyerInfirmerie(EnvoiInfirmerieBody("00000000-0000-0000-0000-000000000007", true)) },
            ),
        )
    }
}
