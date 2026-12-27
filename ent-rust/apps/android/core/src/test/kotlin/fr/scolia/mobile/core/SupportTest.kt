package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Support ScolIA (socle 28, MS8) : qui le voit, ce que l'on accorde, contrat. */
class SupportTest {
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)
    private val droit = listOf(Droit("support.demander", "etablissement"))
    private fun client(s: Transport) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle" })

    @Test
    fun visible_avec_le_droit_seulement() {
        assertTrue(Capacites.espacePour(me("direction"), droit).contient(Support.MODULE))
        assertFalse(Capacites.espacePour(me("direction"), emptyList()).contient(Support.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), droit).contient(Support.MODULE))
    }

    @Test
    fun ce_que_la_direction_accorde_se_lit_avant_de_signer() {
        val a = AutorisationSupport("a", domaines = listOf("structure", "notes"), dureeMinutes = 90, sujet = "5e B", etat = "demandee")
        assertEquals(
            listOf(
                "Ce qui s'ouvre, en lecture seule : Classes et élèves inscrits, Évaluations (sans les notes)",
                "Limité à : 5e B", "Les noms sont masqués", "Pendant 1 h 30 au plus",
            ),
            Support.portee(a),
        )
        assertEquals(listOf("45 minutes", "1 heure", "4 heures"), listOf(45, 60, 240).map(Support::duree))
        val l = listOf(a.copy(id = "t", etat = "terminee"), a.copy(id = "o", etat = "accordee", finLe = "2027-01-11T10:05:00Z"), a)
        assertEquals(listOf("a", "o", "t"), Support.trier(l).map { it.id })
        assertEquals("En cours, se ferme le 11/01/2027 à 11:05", Support.etatAutorisation(l[1]))
        assertEquals(1, Support.aDecider(VueSupport(autorisations = l, peutAutoriser = true)))
        assertEquals(0, Support.aDecider(VueSupport(autorisations = l)))
        assertTrue(Support.valide("Panne", "Texte") && !Support.valide("ab", "Texte") && !Support.valide("Panne", " "))
    }

    @Test
    fun le_mot_de_passe_ne_s_ecrit_nulle_part_et_un_refus_ne_ferme_pas_la_session() = runTest {
        assertFalse("secret" in DeciderAutorisationSupport(true, "secret").toString())
        val s = FauxServeur(mapOf("PUT /support/autorisations/a1" to ReponseHttp(403, "Mot de passe actuel incorrect.")))
        assertFailsWith<ErreurApi.Interdit> { client(s).deciderAutorisationSupport("a1", DeciderAutorisationSupport(true, "faux")) }
        assertTrue("\"mot_de_passe\":\"faux\"" in s.recues.single().corps!!)
    }

    @Test
    fun la_passkey_remplace_le_mot_de_passe() = runTest {
        val s = FauxServeur(
            mapOf(
                "POST /auth/passkey/confirmer/start" to ReponseHttp(200, """{"token":"t1","options":{"publicKey":{"challenge":"Y2hhbGxlbmdl","rpId":"scolia.fr","allowCredentials":[]}},"expires_at":"2027-01-11T10:05:00Z"}"""),
                "POST /auth/passkey/confirmer/finish" to ReponseHttp(200, """{"preuve":"p1"}"""),
            ),
        )
        assertEquals("p1", client(s).confirmerParPasskey(FauxPasskey(), "scolia.fr"))
        assertTrue("\"token\":\"t1\"" in s.recues.last().corps!!)
        assertFalse("p1" in PreuveConfirmation("p1").toString())
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "support",
            mapOf(
                "lire" to { c ->
                    val v = c.support()
                    assertEquals(1, Support.aDecider(v))
                    assertTrue(v.demandes.single().messages[1].editeur && v.urgences.size == 1)
                    assertEquals(listOf("11/01/2027 à 10:10 : Classes et élèves inscrits, 28 lignes"), Support.rapport(v.autorisations[1]))
                },
                "ouvrir" to { c -> assertEquals(13, c.ouvrirDemandeSupport(OuvrirDemandeSupport("panne", "genant", "Objet", "Texte"))) },
                "ecrire" to { c -> c.ecrireDemandeSupport("d1", "Merci") },
                "changer" to { c -> c.changerDemandeSupport("d1", "close") },
                "decider" to { c -> c.deciderAutorisationSupport("a1", DeciderAutorisationSupport(false)) },
                "revoquer" to { c -> c.couperAutorisationSupport("a1") },
            ),
        )
    }
}
