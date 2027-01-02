package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** CDI mobile (socle 45, BIB3) : décodage du JSON du serveur, requêtes émises, règles d'écran, visibilité par profil. */
class CdiTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun mes_prets_et_reservations_decodent_et_se_trient() = runTest {
        val s = FauxServeur(mapOf("GET /cdi/moi/prets" to ReponseHttp(200,
            """{"prets":[{"id":"p1","exemplaire_id":"x1","code_barres":"CDI1","titre":"Vendredi","ouvert_le":"2026-12-01T10:00:00Z","echeance":"2026-12-22","prolongations":0,"en_retard":false},
               {"id":"p2","exemplaire_id":"x2","code_barres":"CDI2","titre":null,"ouvert_le":"2026-11-01T10:00:00Z","echeance":"2026-11-20","prolongations":1,"en_retard":true,"champ_futur":1}],
              "reservations":[{"id":"r1","notice_id":"n1","titre":"Dune","etat":"en_attente","rang":2,"expire_le":null},
               {"id":"r2","notice_id":"n2","titre":"Emma","etat":"disponible","rang":null,"expire_le":"2026-12-24T00:00:00Z"}]}""")))
        val m = client(s).mesPretsCdi()
        val tries = Cdi.pretsTries(m.prets)
        assertEquals("p2", tries.first().id)
        assertEquals("Document (en retard)", Cdi.libellePret(tries.first()))
        assertEquals("à rendre le 20/11/2026 · prolongé 1 fois", Cdi.libelleEcheance(tries.first()))
        assertEquals("En attente · rang 2", Cdi.libelleReservation(m.reservations[0]))
        assertEquals("Disponible jusqu'au 24/12/2026", Cdi.libelleReservation(m.reservations[1]))
    }

    @Test
    fun la_famille_ne_voit_que_des_nombres() = runTest {
        val s = FauxServeur(mapOf("GET /cdi/enfants/e1/prets" to ReponseHttp(200, """{"en_cours":3,"en_retard":1,"prochaine_echeance":"2026-12-22"}""")))
        val p = client(s).pretsEnfantCdi("e1")
        assertEquals("3 prêts en cours, dont 1 en retard", Cdi.libelleFamille(p))
        assertEquals("Aucun prêt en cours", Cdi.libelleFamille(PretsEnfantCdi()))
    }

    @Test
    fun la_recherche_encode_le_texte_et_dit_si_on_peut_reserver() = runTest {
        val s = FauxServeur(mapOf("GET /cdi/notices?q=le%20petit&limite=20" to ReponseHttp(200,
            """[{"id":"n1","nature":"livre","titre":"Le petit prince","auteurs":[{"autorite_id":"a","nom":"Saint-Exupéry","prenom":"Antoine","role":"auteur"}],"exemplaires":2,"disponibles":0,"etat":"actif"},
               {"id":"n2","titre":"Autre","exemplaires":1,"disponibles":1}]""")))
        val l = client(s).chercherNoticesCdi("le petit")
        assertTrue(Cdi.reservable(l[0]))
        assertFalse(Cdi.reservable(l[1]))
        assertEquals("Tout est sorti : tu peux réserver", Cdi.libelleDisponibilite(l[0]))
        assertEquals("1 disponible sur 1", Cdi.libelleDisponibilite(l[1]))
    }

    @Test
    fun prolonger_reserver_et_annuler_emettent_les_bonnes_requetes() = runTest {
        val s = FauxServeur(mapOf(
            "POST /cdi/moi/prets/p1/prolongation" to ReponseHttp(200, """{"id":"p1","exemplaire_id":"x1","code_barres":"CDI1","titre":"Vendredi","ouvert_le":"2026-12-01T10:00:00Z","echeance":"2027-01-05","prolongations":1,"en_retard":false}"""),
            "POST /cdi/moi/reservations" to ReponseHttp(200, """{"id":"r9","notice_id":"n1","titre":"Dune","etat":"en_attente","rang":1,"expire_le":null}"""),
            "POST /cdi/moi/reservations/r9/annulation" to ReponseHttp(204, ""),
        ))
        val c = client(s)
        assertEquals("2027-01-05", c.prolongerPretCdi("p1", "k1").echeance)
        assertEquals("r9", c.reserverNoticeCdi("n1", "k2").id)
        c.annulerReservationCdi("r9", "k3")
        assertEquals(listOf("k1", "k2", "k3"), s.recues.map { it.entetes["Idempotency-Key"] })
        assertTrue(s.recues[1].corps!!.contains("\"notice_id\":\"n1\""))
        assertNull(s.recues[0].entetes["X-Inconnu"])
    }

    @Test
    fun le_cdi_se_montre_a_l_eleve_et_a_la_famille_seulement() {
        fun me(role: String, eleve: String? = null) = Me("u1", "x@y.fr", "e1", role, eleve)
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(Cdi.MODULE))
        assertTrue(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(Cdi.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(Cdi.MODULE))
        assertEquals("/cdi/", Cdi.PREFIXE_CHEMINS)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "cdi",
            mapOf(
                "mes_prets" to { c -> c.mesPretsCdi() },
                "prets_enfant" to { c -> c.pretsEnfantCdi("e1") },
                "notices" to { c -> c.chercherNoticesCdi("dune") },
            ),
        )
    }
}

/** Gestes de la famille ajoutés au web (paquets 25 à 28) : mêmes adresses et mêmes corps sur le mobile. */
class GestesFamilleTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun signaler_demander_les_titres_et_accuser_appellent_le_serveur() = runTest {
        val s = FauxServeur(mapOf(
            "POST /accords/mes/signaler" to ReponseHttp(204, ""),
            "GET /cdi/enfants/e1/retards" to ReponseHttp(200, """["Dune"]"""),
            "POST /cdi/enfants/e1/titres/demande" to ReponseHttp(204, ""),
            "POST /inclusion/mes-convocations/r1/accuse" to ReponseHttp(204, ""),
        ))
        val c = client(s)
        c.signalerAccord("image", "e1", "erreur", "k1")
        c.signalerAccord("image", null, "refus")
        assertEquals(listOf("Dune"), c.titresEnRetardCdi("e1"))
        c.demanderTitresCdi("e1", "k2")
        c.accuserConvocation("r1", "releve", "k3")
        assertEquals("""{"objet_code":"image","eleve_id":"e1","nature":"erreur"}""", s.recues[0].corps)
        assertEquals("""{"objet_code":"image","nature":"refus"}""", s.recues[1].corps)
        assertEquals("""{"objet":"releve"}""", s.recues.last().corps)
    }

    @Test
    fun les_accuses_deja_faits_sont_decodes() = runTest {
        val s = FauxServeur(mapOf("GET /inclusion/mes-convocations" to ReponseHttp(200,
            """[{"reunion_id":"r1","eleve_id":"e1","nom":"N","prenom":"P","nature":"ess","jour":"2027-01-05","statut":"prevue","qualite":"famille","accuse_convocation":true,"accuse_releve":false}]""")))
        val l = client(s).mesConvocations()
        assertTrue(l[0].accuseConvocation)
        assertFalse(l[0].accuseReleve)
    }
}
