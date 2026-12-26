package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** « Mes coordonnées » (socle 4, A2) : décodage, requêtes émises, règles d'écran, droits, contrat. */
class MesCoordonneesTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val liste = """{"adresses_masquees":false,"coordonnees":[
      {"id":"c2","type_":"mobile","valeur":"+33612345678","libelle":null,"usages":["notifications","urgence"],"principal":false,"verifiee_le":null,"verification_voie":null,"a_verifier":false,"delivrabilite":"inconnue","source":"personne","du":"2026-09-02T08:00:00Z","au":null,"remplace_id":null},
      {"id":"c1","type_":"email","valeur":"a@b.fr","libelle":"Perso","usages":["connexion","notifications"],"principal":true,"verifiee_le":"2026-09-01T08:00:00Z","verification_voie":"email","a_verifier":false,"delivrabilite":"ok","source":"personne","du":"2026-09-01T08:00:00Z","au":null,"remplace_id":null},
      {"id":"c0","type_":"email","valeur":"ancien@b.fr","libelle":null,"usages":[],"principal":false,"verifiee_le":null,"verification_voie":null,"a_verifier":true,"delivrabilite":"ok","source":"personne","du":"2026-01-01T08:00:00Z","au":"2026-09-01T08:00:00Z","remplace_id":null}]}"""

    @Test
    fun lecture_et_coordonnees_en_vigueur() = runTest {
        val s = FauxServeur(mapOf("GET /dossier/moi/coordonnees" to ReponseHttp(200, liste)))
        val l = client(s).mesCoordonnees()
        val v = MesCoordonnees.enVigueur(l.coordonnees)
        assertEquals(listOf("c1", "c2"), v.map { it.id })  // l'ancienne (fermée) est écartée, par type
        assertEquals("Vérifiée", MesCoordonnees.libelleVerification(v[0]))
        assertEquals("Déclarée, non vérifiée", MesCoordonnees.libelleVerification(v[1]))
        assertEquals("À vérifier : la valeur n'a pas pu être contrôlée", MesCoordonnees.libelleVerification(l.coordonnees[2]))
        assertEquals(listOf("notifications"), MesCoordonnees.usagesModifiables(v[0]))  // « connexion » n'est pas modifiable
        assertEquals("Connexion à mon compte", MesCoordonnees.libelleUsage("connexion"))
        assertEquals("Téléphone mobile", MesCoordonnees.libelleType("mobile"))
    }

    @Test
    fun saisie_bornee() {
        assertNull(MesCoordonnees.saisie("inconnu", "a@b.fr", "", emptyList()))
        assertNull(MesCoordonnees.saisie("email", "  ", "", emptyList()))
        assertNull(MesCoordonnees.saisie("email", "x".repeat(MesCoordonnees.VALEUR_MAX + 1), "", emptyList()))
        assertNull(MesCoordonnees.saisie("email", "a@b.fr", "l".repeat(MesCoordonnees.LIBELLE_MAX + 1), emptyList()))
        val ok = MesCoordonnees.saisie("email", " a@b.fr ", " Travail ", listOf("notifications", "connexion"))!!
        assertEquals(CoordonneeSaisie("email", "a@b.fr", "Travail", listOf("notifications")), ok)
        assertEquals(listOf("urgence"), MesCoordonnees.basculer(listOf("notifications", "urgence"), "notifications"))
        assertEquals(listOf("urgence", "facturation"), MesCoordonnees.basculer(listOf("urgence"), "facturation"))
    }

    @Test
    fun ajouter_remplacer_usages_retirer() = runTest {
        val coord = """{"id":"c3","type_":"email","valeur":"n@b.fr","libelle":null,"usages":["notifications"],"principal":false,"verifiee_le":null,"verification_voie":null,"a_verifier":false,"delivrabilite":"inconnue","source":"personne","du":"2026-10-01T08:00:00Z","au":null,"remplace_id":null}"""
        val s = FauxServeur(mapOf(
            "POST /dossier/moi/coordonnees" to ReponseHttp(201, coord),
            "PUT /dossier/moi/coordonnees/c3" to ReponseHttp(200, coord),
            "POST /dossier/moi/coordonnees/c3/usages" to ReponseHttp(200, coord),
            "POST /dossier/moi/coordonnees/c3/retirer" to ReponseHttp(204, ""),
        ))
        val c = client(s)
        assertEquals("c3", c.ajouterCoordonnee(CoordonneeSaisie("email", "n@b.fr", null, listOf("notifications")), "k1").id)
        assertEquals("""{"type_":"email","valeur":"n@b.fr","usages":["notifications"]}""".replace(""","libelle":null""", ""), s.recues.last().corps!!.replace(""","libelle":null""", ""))
        c.remplacerCoordonnee("c3", CoordonneeRemplacement("m@b.fr"), "k2")
        assertEquals("""{"valeur":"m@b.fr","nature":"remplacement"}""", s.recues.last().corps)
        c.usagesCoordonnee("c3", CoordonneeUsages(listOf("urgence")), "k3")
        assertTrue(s.recues.last().corps!!.contains(""""usages":["urgence"]"""))
        c.retirerCoordonnee("c3", "k4")
        assertEquals("POST", s.recues.last().methode)
        assertEquals("mes-coordonnees-retirer:c3", MesCoordonnees.intention("retirer", "c3"))
        // Des usages différents sont un autre geste ; le même choix dans un autre ordre est le même.
        fun usages(vararg u: String) = MesCoordonnees.intentionUsages("c3", CoordonneeUsages(u.toList()))
        assertEquals(usages("urgence", "facturation"), usages("facturation", "urgence"))
        assertTrue(usages("urgence") != usages("facturation") && usages("urgence").startsWith(MesCoordonnees.familleUsages("c3")))
        assertTrue(MesCoordonnees.intentionRemplacer("c3", CoordonneeRemplacement("x")) != MesCoordonnees.intentionRemplacer("c3", CoordonneeRemplacement("x", "correction")))
    }

    @Test
    fun le_module_se_montre_aux_familles_et_aux_eleves() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(MesCoordonnees.MODULE))
        assertTrue(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(MesCoordonnees.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(MesCoordonnees.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "mes_coordonnees",
            mapOf(
                "liste" to { c -> c.mesCoordonnees() },
                "ajouter" to { c -> c.ajouterCoordonnee(CoordonneeSaisie("email", "n@b.fr", null, emptyList())) },
                "remplacer" to { c -> c.remplacerCoordonnee("c1", CoordonneeRemplacement("m@b.fr")) },
                "usages" to { c -> c.usagesCoordonnee("c1", CoordonneeUsages(listOf("urgence"))) },
                "retirer" to { c -> c.retirerCoordonnee("c1") },
            ),
        )
    }
}
