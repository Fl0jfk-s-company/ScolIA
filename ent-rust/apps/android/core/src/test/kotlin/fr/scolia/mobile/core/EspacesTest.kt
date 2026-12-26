package fr.scolia.mobile.core

import kotlinx.coroutines.runBlocking
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class EspacesTest {
    private class Faux : Transport {
        val recues = mutableListOf<RequeteHttp>()
        var urlEnvoi = "https://stockage.exemple/seau/cle?sig=1"

        override suspend fun executer(requete: RequeteHttp): ReponseHttp {
            recues += requete
            return when {
                requete.url.endsWith("/depots") -> ReponseHttp(
                    200,
                    """{"resultat":"autorise","reservation_id":"r1","url":"$urlEnvoi","en_tetes":[["content-length","3"],["content-type","application/pdf"]],"expire_le":"2026-01-01T00:00:00Z","nom":"a.pdf","methode":"PUT"}""",
                )
                requete.url.endsWith("/versions") -> ReponseHttp(
                    200,
                    """[{"id":"v","numero":2,"auteur_nom":"A","cree_le":"2026-01-01T00:00:00Z","commentaire":null,"taille":3,"type_reel":"application/pdf","origine":"depot","etat":"disponible","courante":true,"restaure_de_numero":null}]""",
                )
                requete.methode == "GET" && requete.url.endsWith("/corbeille") -> ReponseHttp(
                    200,
                    """[{"genre":"dossier","id":"d9","nom":"Vieux","supprime_le":"2026-01-01T00:00:00Z","auteur_nom":"A","purge_le":"2026-02-01T00:00:00Z","figee":false}]""",
                )
                requete.url.endsWith("/espaces/e1") -> ReponseHttp(
                    200,
                    """{"espace":{"id":"e1","type_espace":"partage","libelle":"Équipe","role":"animateur"},"membres":[{"personne_id":"p1","nom_affiche":"B","role":"lecteur","depuis":"2026-01-01"}]}""",
                )
                else -> ReponseHttp(200, "")
            }
        }
    }

    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private fun client(t: Transport) = ApiClient("https://etab.exemple", t, { "jeton" }, appli = "android/1.0 (build 1)", nouvelleCle = { "cle" })

    @Test
    fun `l envoi au magasin ne porte jamais le jeton et finit par la validation`(): Unit = runBlocking {
        val t = Faux()
        client(t).envoyerFichierEspace("e1", null, "a.pdf", "application/pdf", byteArrayOf(1, 2, 3))
        val (demande, envoi, fin) = t.recues
        assertTrue(demande.corps!!.contains("\"si_existe\":\"nouveau_fichier\""))
        assertEquals("PUT", envoi.methode)
        assertNull(envoi.entetes["Authorization"])
        assertNull(envoi.entetes["content-length"])
        assertEquals(3, envoi.corpsOctets!!.size)
        assertTrue(fin.url.endsWith("/espaces/depots/r1/finaliser"))
    }

    @Test
    fun `l adresse relative passe par l API avec la session`(): Unit = runBlocking {
        val t = Faux().apply { urlEnvoi = "/espaces/envoi/jt" }
        client(t).envoyerFichierEspace("e1", "d1", "a.pdf", null, byteArrayOf(1))
        val envoi = t.recues[1]
        assertEquals("https://etab.exemple/espaces/envoi/jt", envoi.url)
        assertNotNull(envoi.entetes["Authorization"])
    }

    @Test
    fun `versions corbeille et membres appellent les bonnes routes`(): Unit = runBlocking {
        val t = Faux()
        val c = client(t)
        assertEquals(2, c.versionsFichierEspace("f1").single().numero)
        c.restaurerVersionEspace("f1", 1)
        val ligne = c.corbeilleEspace("e1").single()
        c.restaurerCorbeilleEspace(ligne)
        assertEquals("lecteur", c.detailEspace("e1").membres.single().role)
        c.ajouterMembreEspace("e1", "p2", "contributeur")
        c.retirerMembreEspace("e1", "p1")
        c.quitterEspace("e1")
        c.mettreFichierCorbeille("f1")
        c.mettreDossierCorbeille("d1")
        val vues = t.recues.map { it.methode + " " + it.url.removePrefix("https://etab.exemple") }
        assertEquals(
            listOf(
                "GET /espaces/elements/f1/versions",
                "POST /espaces/elements/f1/versions/1/restaurer",
                "GET /espaces/e1/corbeille",
                "POST /espaces/corbeille/restaurer",
                "GET /espaces/e1",
                "POST /espaces/e1/membres",
                "DELETE /espaces/e1/membres/p1",
                "POST /espaces/e1/quitter",
                "POST /espaces/elements/f1/corbeille",
                "POST /espaces/dossiers/d1/corbeille",
            ),
            vues,
        )
        assertTrue(t.recues[3].corps!!.contains("\"genre\":\"dossier\""))
    }

    @Test
    fun `refus avant envoi`() {
        assertNotNull(Espaces.refus("a.doc", 10))
        assertNotNull(Espaces.refus("a.pdf", 0))
        assertNotNull(Espaces.refus("a.pdf", Espaces.TAILLE_MAX + 1))
        assertNull(Espaces.refus("a.docx", 10))
    }

    @Test
    fun `seuls les personnels habilités voient le module`() {
        val droit = listOf(Droit("espaces.utiliser", "etablissement"))
        assertTrue(Capacites.espacePour(me("prof"), droit).contient(MODULE_ESPACES))
        assertFalse(Capacites.espacePour(me("parent"), droit).contient(MODULE_ESPACES))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(MODULE_ESPACES))
    }
}
