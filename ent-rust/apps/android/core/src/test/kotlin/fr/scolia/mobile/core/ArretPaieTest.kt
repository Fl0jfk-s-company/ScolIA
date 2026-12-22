package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** « Arrêté de la paie » (socle 49, RH-M1) : décodage du JSON du serveur, requêtes émises, règles d'écran, droits. */
class ArretPaieTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun resume_motif_et_arret() = runTest {
        val s = FauxServeur(mapOf(
            "GET /paie/periodes" to ReponseHttp(200, """[{"id":"p0","employeur_id":"e","mois":"2026-11-01","etat":"arretee"},{"id":"p1","employeur_id":"e","mois":"2026-12-01","etat":"ouverte"}]"""),
            "GET /paie/periodes/p1/controles" to ReponseHttp(200, """[{"code":"heures_manquantes","gravite":"bloquante","salarie_id":"s1","message":"Aucune heure","motivee":false},{"code":"tardive","gravite":"avertissement","salarie_id":"s2","message":"Tardive","motivee":false}]"""),
            "POST /paie/periodes/p1/anomalies-motivees" to ReponseHttp(204, ""),
            "POST /paie/periodes/p1/arret" to ReponseHttp(200, """{"id":"p1","employeur_id":"e","mois":"2026-12-01","etat":"arretee"}"""),
        ))
        val c = client(s)
        val periodes = ArretPaie.trier(c.paiePeriodes())
        assertEquals(listOf("p1", "p0"), periodes.map { it.id })
        assertEquals("décembre 2026", ArretPaie.moisEnLettres(periodes[0].mois))
        assertEquals("Arrêtée", ArretPaie.libelleEtat(periodes[1].etat))
        val anomalies = c.paieControles("p1")
        assertEquals(1, ArretPaie.bloquantesRestantes(anomalies))
        assertEquals("1 anomalie bloquante à motiver, 1 avertissement.", ArretPaie.resume(anomalies))
        assertFalse(ArretPaie.arretable(periodes[0], anomalies))
        assertFalse(ArretPaie.motifValide("ab"))
        assertTrue(ArretPaie.motifValide("  Salarié en congé sans solde  "))
        c.paieMotiverAnomalie("p1", anomalies[0], " Congé sans solde ", "k1")
        assertTrue(s.recues.last().corps!!.contains("\"salarie_id\":\"s1\""))
        assertTrue(s.recues.last().corps!!.contains("\"motif\":\"Congé sans solde\""))
        val motivees = anomalies.map { it.copy(motivee = true) }
        assertTrue(ArretPaie.arretable(periodes[0], motivees))
        assertFalse(ArretPaie.arretable(periodes[1], motivees))
        assertEquals("Aucune anomalie bloquante : la période peut être arrêtée. (1 avertissement)", ArretPaie.resume(motivees))
        assertEquals("arretee", c.paieArreter("p1", "k2").etat)
        assertEquals(ArretPaie.AUCUNE_ANOMALIE, ArretPaie.resume(emptyList()))
    }

    @Test
    fun l_arrete_se_montre_selon_les_droits() {
        fun me(role: String, eleve: String? = null) = Me("u1", "x@y.fr", "e1", role, eleve)
        assertTrue(Capacites.espacePour(me("direction"), listOf(Droit("paie.arreter", "etablissement"))).contient(ArretPaie.MODULE))
        assertFalse(Capacites.espacePour(me("direction"), listOf(Droit("paie.lire", "etablissement"))).contient(ArretPaie.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(ArretPaie.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "arret_paie",
            mapOf(
                "periodes" to { c -> c.paiePeriodes() },
                "controles" to { c -> c.paieControles("p1") },
                "arret" to { c -> c.paieArreter("p1") },
            ),
        )
    }
}
